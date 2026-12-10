//! Expands a transient service constructor into a callable function and descriptor.

use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::{
    FnArg, Ident, ItemFn, Meta, Pat, Path, Result, ReturnType, Token, Type,
    parse::{Parse, ParseStream},
    punctuated::Punctuated,
};

use crate::support;
use crate::type_check::{require_explicit_type, validate_signature};

pub(crate) fn expand(
    args: TokenStream,
    mut function: ItemFn,
    lifetime: TokenStream,
    attribute: &str,
) -> Result<TokenStream> {
    let bindings = parse_bindings(args, &function, attribute)?;

    if let Some(activation) = function.attrs.iter().find(|attr| {
        attr.path()
            .segments
            .last()
            .is_some_and(|segment| segment.ident == "service" || segment.ident == "singleton")
    }) {
        return Err(support::unsupported(
            activation,
            "service constructors may have only one #[service] or #[singleton] activation",
        ));
    }

    let name = function.sig.ident.clone();
    let vis = function.vis.clone();
    let sig = &function.sig;

    validate_signature(sig)?;

    let mut deps = Vec::new();
    let mut dep_types = Vec::new();
    let mut dep_arg_names = Vec::new();
    for input in &sig.inputs {
        let FnArg::Typed(input) = input else {
            return Err(support::unsupported(
                input,
                "service constructors cannot take a self receiver",
            ));
        };
        let Pat::Ident(binding) = input.pat.as_ref() else {
            return Err(support::unsupported(
                &input.pat,
                "use a named service dependency without destructuring",
            ));
        };
        if binding.by_ref.is_some() || binding.subpat.is_some() {
            return Err(support::unsupported(
                &input.pat,
                "use a plain or mutable dependency name",
            ));
        }
        if let Some(marker) = input.attrs.iter().find(|attr| is_input_marker(attr.path())) {
            return Err(support::unsupported(
                marker,
                "service constructors do not accept command input markers; declare only service dependencies",
            ));
        }
        if let Some(attr) = input
            .attrs
            .iter()
            .find(|attr| attr.path().is_ident("cfg") || attr.path().is_ident("cfg_attr"))
        {
            return Err(support::unsupported(
                attr,
                "conditional service dependency parameters are not supported",
            ));
        }

        require_explicit_type(&input.ty)?;
        if matches!(support::ungroup(&input.ty), Type::Reference(_)) {
            return Err(support::unsupported(
                &input.ty,
                "borrowed service dependencies are unsupported; use an owned dependency type",
            ));
        }

        let raw = binding.ident.to_string();
        // #[inject(key = "…")] overrides the
        // parameter-name identity, so the Rust name may change freely.
        let declared = inject_key(&input.attrs)
            .unwrap_or_else(|| raw.strip_prefix("r#").unwrap_or(&raw).to_string());
        let (kind, service_ty, ownership) = dependency_kind(&input.ty)?;
        deps.push(Dep {
            name: syn::LitStr::new(&declared, binding.ident.span()),
            service_ty,
            kind,
            ownership,
            full_ty: (*input.ty).clone(),
        });
        dep_types.push((*input.ty).clone());
        dep_arg_names.push(binding.ident.clone());
    }

    let output = match &sig.output {
        ReturnType::Default => syn::parse_quote!(()),
        ReturnType::Type(_, ty) => {
            require_explicit_type(ty)?;
            (**ty).clone()
        }
    };
    let service_identity_ty = result_success_type(&output).unwrap_or_else(|| output.clone());

    let facade = support::facade_path(name.span())?;
    let raw = name.to_string();
    let declared = raw.strip_prefix("r#").unwrap_or(&raw);
    let service_name = syn::LitStr::new(declared, name.span());
    let gates = support::conditional_attrs(&function.attrs)?;

    let dep_entries = deps.iter().map(|dep| {
        let dep_name = &dep.name;
        let service_ty = &dep.service_ty;
        let ctor = match dep.kind {
            DepKind::Required => quote!(required_typed),
            DepKind::Optional => quote!(optional_typed),
        };
        let ownership = match dep.ownership {
            DepOwnership::Owned => quote!(#facade::__internal::DependencyOwnership::Owned),
            DepOwnership::Shared => quote!(#facade::__internal::DependencyOwnership::Shared),
        };
        quote! {
            #facade::__internal::DependencyRequest::#ctor(
                #facade::__internal::ServiceIdentity::<#service_ty>::new(#dep_name).as_ref(),
                ::core::any::TypeId::of::<#service_ty>(),
                #ownership,
            )
        }
    });

    let dep_assertions: Vec<TokenStream> = deps
        .iter()
        .filter(|dep| dep.ownership == DepOwnership::Shared)
        .map(|dep| shared_assertion(&dep.full_ty, dep.kind, &dep.service_ty))
        .collect();

    let mode = if sig.asyncness.is_some() {
        quote!(#facade::__internal::ConstructorMode::Async)
    } else {
        quote!(#facade::__internal::ConstructorMode::Sync)
    };

    let hidden = format_ident!(
        "__COCONSOLE_SERVICE_DESCRIPTOR_{}",
        name.to_string().trim_start_matches("r#"),
        span = name.span()
    );

    let asynchronous = sig.asyncness.is_some();
    let error_ty = result_error_type(&output)
        .unwrap_or_else(|| syn::parse_quote!(::core::convert::Infallible));
    let wrapper = format_ident!(
        "__coconsole_service_invoke_{}",
        name.to_string().trim_start_matches("r#"),
        span = name.span()
    );
    let erased_wrapper = erased_wrapper_name(&name);
    let registry = format_ident!("__coconsole_services", span = name.span());
    let await_suffix = if asynchronous {
        quote!(.await)
    } else {
        TokenStream::new()
    };
    let resolve_call = |dep: &Dep, async_mode: bool| -> TokenStream {
        let dep_name = &dep.name;
        let service_ty = &dep.service_ty;
        let identity = quote! {
            #facade::__internal::ServiceIdentity::<#service_ty>::new(#dep_name)
        };
        let base = match (dep.kind, dep.ownership, is_dyn_trait(service_ty)) {
            (DepKind::Required, DepOwnership::Owned, _) => "resolve_transient_erased",
            (DepKind::Required, DepOwnership::Shared, false) => "resolve_singleton_erased",
            (DepKind::Required, DepOwnership::Shared, true) => "resolve_singleton_trait",
            (DepKind::Optional, DepOwnership::Owned, _) => "resolve_optional_transient_erased",
            (DepKind::Optional, DepOwnership::Shared, false) => "resolve_optional_singleton_erased",
            (DepKind::Optional, DepOwnership::Shared, true) => "resolve_optional_singleton_trait",
        };
        // Same runtime dispatch rule as command handlers: an async
        // invoker always calls the async trait API and the container
        // selects the registered resolver.
        let use_async = async_mode;
        let method = if use_async {
            format_ident!("{base}_async")
        } else {
            format_ident!("{base}")
        };
        let await_suffix = if use_async {
            quote!(.await)
        } else {
            TokenStream::new()
        };
        if is_dyn_trait(service_ty) {
            quote!(#registry.#method::<#service_ty>(#dep_name) #await_suffix)
        } else {
            quote!(#registry.#method(#identity) #await_suffix)
        }
    };
    let carried_of = |dep: &Dep| -> TokenStream {
        if is_dyn_trait(&dep.service_ty) {
            quote!(#facade::__internal::erase_trait_resolution_error(error))
        } else {
            quote!(error)
        }
    };
    let dep_resolves = |erased: bool, async_mode: bool| -> Vec<TokenStream> {
        deps.iter()
            .zip(dep_arg_names.iter())
            .map(|(dep, arg_name)| {
                let call = resolve_call(dep, async_mode);
                let carried = carried_of(dep);
                let dep_name = &dep.name;
                if erased {
                    quote! {
                        let #arg_name = match #call {
                            ::core::result::Result::Ok(value) => value,
                            ::core::result::Result::Err(error) => {
                                return ::core::result::Result::Err(
                                    #facade::__internal::ErasedInvokeError::Dependency(
                                        #facade::__internal::erase_dependency_error(
                                            #dep_name,
                                            #carried,
                                        ),
                                    ),
                                );
                            }
                        };
                    }
                } else {
                    quote! {
                        let #arg_name = match #call {
                            ::core::result::Result::Ok(value) => value,
                            ::core::result::Result::Err(error) => {
                                return ::core::result::Result::Err(
                                    #facade::__internal::TypedInvokeError::Dependency(
                                        #dep_name,
                                        #carried,
                                    ),
                                );
                            }
                        };
                    }
                }
            })
            .collect()
    };
    let constructor_body = |erased: bool| -> TokenStream {
        let call = quote!(#name(#(#dep_arg_names),*) #await_suffix);
        match (result_success_type(&output).is_some(), erased) {
            (true, false) => quote! {
                match #call {
                    ::core::result::Result::Ok(value) => ::core::result::Result::Ok(value),
                    ::core::result::Result::Err(error) => ::core::result::Result::Err(
                        #facade::__internal::TypedInvokeError::Constructor(error),
                    ),
                }
            },
            (false, false) => quote!(::core::result::Result::Ok(#call)),
            (true, true) => quote! {
                match #call {
                    ::core::result::Result::Ok(value) => ::core::result::Result::Ok(
                        ::std::boxed::Box::new(value) as ::std::boxed::Box<dyn ::core::any::Any>,
                    ),
                    ::core::result::Result::Err(error) => ::core::result::Result::Err(
                        #facade::__internal::ErasedInvokeError::Constructor(
                            #facade::__internal::ErasedErrorValue(error).erase_error_payload(),
                        ),
                    ),
                }
            },
            (false, true) => quote! {
                ::core::result::Result::Ok(
                    ::std::boxed::Box::new(#call) as ::std::boxed::Box<dyn ::core::any::Any>,
                )
            },
        }
    };
    let typed_wrapper = |resolves: &[TokenStream], body: &TokenStream| -> TokenStream {
        if asynchronous {
            quote! {
                #(#gates)*
                #[doc(hidden)]
                #[allow(non_snake_case)]
                fn #wrapper(
                    #registry: &#facade::FrozenServices,
                ) -> ::core::pin::Pin<
                    ::std::boxed::Box<dyn ::core::future::Future<
                        Output = ::core::result::Result<
                            #service_identity_ty,
                            #facade::__internal::TypedInvokeError<#error_ty>,
                        >,
                    > + ::core::marker::Send + '_>,
                > {
                    ::std::boxed::Box::pin(async move {
                        #(#resolves)*
                        #body
                    })
                }
            }
        } else {
            quote! {
                #(#gates)*
                #[doc(hidden)]
                #[allow(non_snake_case)]
                fn #wrapper(#registry: &#facade::FrozenServices) -> ::core::result::Result<
                    #service_identity_ty,
                    #facade::__internal::TypedInvokeError<#error_ty>,
                > {
                    #(#resolves)*
                    #body
                }
            }
        }
    };

    let (invocation_ty, invocation_value, helper, erased_attach) = if asynchronous {
        let typed = typed_wrapper(&dep_resolves(false, asynchronous), &constructor_body(false));
        let call = quote!(#name(#(#dep_arg_names),*) #await_suffix);
        let erased = erased_invoker(
            &erased_wrapper,
            call,
            &dep_resolves(true, asynchronous),
            &output,
            &facade,
            &gates,
            true,
        );
        let ty = quote!(
            #facade::__internal::TypedAsyncServiceInvoker<#service_identity_ty, #error_ty>
        );
        let value = quote!(#facade::__internal::TypedAsyncServiceInvoker(#wrapper));
        let erased_attach = quote! {
            .with_erased_async_invoker(#erased_wrapper as #facade::__internal::ErasedAsyncServiceInvoker)
        };
        (ty, value, quote!(#typed #erased), erased_attach)
    } else if deps.is_empty() {
        let arg_tys = &dep_types;
        let ty = quote!(fn(#(#arg_tys),*) -> #output);
        let value = quote!(#name as fn(#(#arg_tys),*) -> #output);
        let call = quote!(#name() #await_suffix);
        let helper = erased_invoker(&erased_wrapper, call, &[], &output, &facade, &gates, false);
        let erased_attach = quote! {
            .with_erased_invoker(#erased_wrapper as #facade::__internal::ErasedServiceInvoker)
        };
        (ty, value, helper, erased_attach)
    } else {
        let typed = typed_wrapper(&dep_resolves(false, asynchronous), &constructor_body(false));
        let call = quote!(#name(#(#dep_arg_names),*) #await_suffix);
        let erased = erased_invoker(
            &erased_wrapper,
            call.clone(),
            &dep_resolves(true, asynchronous),
            &output,
            &facade,
            &gates,
            false,
        );
        let ty = quote!(
            #facade::__internal::TypedServiceInvoker<#service_identity_ty, #error_ty>
        );
        let value = quote!(
            #facade::__internal::TypedServiceInvoker(
                #wrapper as fn(&#facade::FrozenServices) -> ::core::result::Result<
                    #service_identity_ty,
                    #facade::__internal::TypedInvokeError<#error_ty>,
                >
            )
        );
        // The async erased wrapper is skipped when a dep mentions Rc:
        // holding it across an await would make the future !Send. Other
        // non-Send dep types are this heuristic's documented boundary; the
        // sync path is unchanged.
        let attach_async = !support::any_type_mentions_rc(&dep_types);
        let erased_async_wrapper = format_ident!(
            "__coconsole_service_erased_async_{}",
            name.to_string().trim_start_matches("r#"),
            span = erased_wrapper.span()
        );
        let erased_async = if attach_async {
            erased_invoker(
                &erased_async_wrapper,
                call.clone(),
                &dep_resolves(true, true),
                &output,
                &facade,
                &gates,
                true,
            )
        } else {
            TokenStream::new()
        };
        let erased_async_attach = if attach_async {
            quote! {
                .with_erased_async_invoker(#erased_async_wrapper as #facade::__internal::ErasedAsyncServiceInvoker)
            }
        } else {
            TokenStream::new()
        };
        let erased_attach = quote! {
            .with_erased_invoker(#erased_wrapper as #facade::__internal::ErasedServiceInvoker)
            #erased_async_attach
        };
        (
            ty,
            value,
            quote!(#typed #erased #erased_async),
            erased_attach,
        )
    };

    let bind = if bindings.is_empty() {
        TokenStream::new()
    } else {
        let entries = bindings.iter().map(|binding| {
            let raw = binding.name.to_string();
            let name = syn::LitStr::new(raw.trim_start_matches("r#"), binding.name.span());
            let object = &binding.object;
            let (sync_resolver, async_resolver) = if sig.asyncness.is_some() {
                let capture = quote! {
                    use #facade::__internal::CaptureConstructorFailure as _;
                    #[allow(unreachable_code)]
                    let original = services
                        .resolve_singleton_async::<#service_identity_ty, #invocation_ty>(
                            #facade::__internal::ServiceIdentity::new(#service_name),
                        )
                        .await
                        .map_err(|error| {
                            error.map_constructor(|failure| {
                                #facade::__internal::ConstructorFailureValue::new(failure)
                                    .capture_constructor_failure()
                            })
                        })?;
                    let shared: ::std::sync::Arc<#object> = original;
                    ::core::result::Result::Ok(shared)
                };
                (
                    quote! {
                        || #facade::__internal::erase_binding::<#object>(|_services| {
                            ::core::result::Result::Err(#facade::__internal::ResolveError::ModeMismatch {
                                name: #service_name,
                                found: #facade::__internal::ConstructorMode::Async,
                            })
                        })
                    },
                    quote! {
                        || #facade::__internal::erase_binding_async::<#object>(|services| {
                            ::std::boxed::Box::pin(async move {
                                #capture
                            })
                        })
                    },
                )
            } else {
                let capture = quote! {
                    use #facade::__internal::CaptureConstructorFailure as _;
                    #[allow(unreachable_code)]
                    let original = services
                        .resolve_singleton::<#service_identity_ty, #invocation_ty>(
                            #facade::__internal::ServiceIdentity::new(#service_name),
                        )
                        .map_err(|error| {
                            error.map_constructor(|failure| {
                                #facade::__internal::ConstructorFailureValue::new(failure)
                                    .capture_constructor_failure()
                            })
                        })?;
                    let shared: ::std::sync::Arc<#object> = original;
                    ::core::result::Result::Ok(shared)
                };
                (
                    quote! {
                        || #facade::__internal::erase_binding::<#object>(|services| {
                            #capture
                        })
                    },
                    if support::trait_object_is_thread_safe(object) {
                        quote! {
                            || #facade::__internal::erase_binding_async::<#object>(|services| {
                                ::std::boxed::Box::pin(async move {
                                    use #facade::__internal::CaptureConstructorFailure as _;
                                    #[allow(unreachable_code)]
                                    let original = services
                                        .resolve_singleton_async::<#service_identity_ty, #invocation_ty>(
                                            #facade::__internal::ServiceIdentity::new(#service_name),
                                        )
                                        .await
                                        .map_err(|error| {
                                            error.map_constructor(|failure| {
                                                #facade::__internal::ConstructorFailureValue::new(failure)
                                                    .capture_constructor_failure()
                                            })
                                        })?;
                                    let shared: ::std::sync::Arc<#object> = original;
                                    ::core::result::Result::Ok(shared)
                                })
                            })
                        }
                    } else {
                        quote! {
                            || #facade::__internal::erase_binding_none()
                        }
                    },
                )
            };
            let binding_mode = if sig.asyncness.is_some() {
                quote!(#facade::__internal::ConstructorMode::Async)
            } else {
                quote!(#facade::__internal::ConstructorMode::Sync)
            };
            quote! {
                #facade::__internal::generated_binding_with_async(
                    #name,
                    #service_name,
                    ::std::any::TypeId::of::<#object>(),
                    #binding_mode,
                    #sync_resolver,
                    #async_resolver,
                )
            }
        });
        quote!(.with_generated_bindings(&[#(#entries),*]))
    };

    strip_markers(&mut function);
    let original = function;
    let name_mod = name.clone();
    let inner_vis: TokenStream = match &vis {
        syn::Visibility::Inherited => quote!(pub(super)),
        other => quote!(#other),
    };

    Ok(quote! {
        #original

        #helper

        #(#dep_assertions)*

        #(#gates)*
        #[doc(hidden)]
        #[allow(non_upper_case_globals)]
        #vis const #hidden: #facade::__internal::ServiceDescriptor<#service_identity_ty, #invocation_ty> =
            #facade::__internal::ServiceDescriptor::generated(
                #facade::__internal::ServiceIdentity::<#service_identity_ty>::new(#service_name),
                #facade::__internal::ServiceLifetime::#lifetime,
                #mode,
                &[#(#dep_entries),*],
                #invocation_value,
            ) #bind #erased_attach;

        #(#gates)*
        #vis mod #name_mod {
            /// The generated service descriptor.
            #inner_vis use super::#hidden as SERVICE;
        }
    })
}

fn erased_wrapper_name(name: &Ident) -> Ident {
    format_ident!(
        "__coconsole_service_erased_{}",
        name.to_string().trim_start_matches("r#"),
        span = name.span()
    )
}

fn erased_invoker(
    wrapper: &Ident,
    call: TokenStream,
    dep_resolves: &[TokenStream],
    output: &Type,
    facade: &Path,
    gates: &[TokenStream],
    asynchronous: bool,
) -> TokenStream {
    let body = if result_success_type(output).is_some() {
        quote! {
            match #call {
                ::core::result::Result::Ok(value) => ::core::result::Result::Ok(
                    ::std::boxed::Box::new(value) as ::std::boxed::Box<dyn ::core::any::Any>,
                ),
                ::core::result::Result::Err(error) => ::core::result::Result::Err(
                    #facade::__internal::ErasedInvokeError::Constructor(
                        #facade::__internal::ErasedErrorValue(error).erase_error_payload(),
                    ),
                ),
            }
        }
    } else {
        quote! {
            ::core::result::Result::Ok(
                ::std::boxed::Box::new(#call) as ::std::boxed::Box<dyn ::core::any::Any>,
            )
        }
    };
    let registry = format_ident!("__coconsole_services", span = wrapper.span());
    let (return_ty, invocation) = if asynchronous {
        (
            quote! {
                ::core::pin::Pin<
                    ::std::boxed::Box<dyn ::core::future::Future<
                        Output = ::core::result::Result<
                            ::std::boxed::Box<dyn ::core::any::Any>,
                            #facade::__internal::ErasedInvokeError,
                        >,
                    > + ::core::marker::Send + '_>,
                >
            },
            quote! {
                ::std::boxed::Box::pin(async move {
                    #(#dep_resolves)*
                    #body
                })
            },
        )
    } else {
        (
            quote! {
                ::core::result::Result<
                    ::std::boxed::Box<dyn ::core::any::Any>,
                    #facade::__internal::ErasedInvokeError,
                >
            },
            quote! {
                #(#dep_resolves)*
                #body
            },
        )
    };
    quote! {
        #(#gates)*
        #[doc(hidden)]
        #[allow(non_snake_case, unused_variables)]
        fn #wrapper(
            #registry: &#facade::FrozenServices,
        ) -> #return_ty {
            use #facade::__internal::EraseErrorMessage as _;
            use #facade::__internal::EraseErrorPayload as _;
            #invocation
        }
    }
}

pub(crate) fn shared_assertion(full_ty: &Type, kind: DepKind, inner: &Type) -> TokenStream {
    let target = match kind {
        DepKind::Optional => quote!(::core::option::Option<::std::sync::Arc<#inner>>),
        DepKind::Required => quote!(::std::sync::Arc<#inner>),
    };
    quote! {
        const _: () = {
            let _ = |value: #full_ty| -> #target { value };
        };
    }
}

pub(crate) fn is_dyn_trait(ty: &Type) -> bool {
    matches!(support::ungroup(ty), Type::TraitObject(object) if object.dyn_token.is_some())
}

struct Binding {
    name: Ident,
    object: Type,
}

impl Parse for Binding {
    fn parse(input: ParseStream<'_>) -> Result<Self> {
        let name = input.parse()?;
        input.parse::<Token![=]>()?;
        let object = input.parse()?;
        if !matches!(&object, Type::TraitObject(object) if object.dyn_token.is_some()) {
            return Err(support::unsupported(
                &object,
                "binding target must be a dyn trait type",
            ));
        }
        Ok(Self { name, object })
    }
}

fn parse_bindings(args: TokenStream, function: &ItemFn, attribute: &str) -> Result<Vec<Binding>> {
    if args.is_empty() {
        return Ok(Vec::new());
    }
    if attribute != "singleton" {
        return Err(support::unsupported(
            &function.sig.ident,
            &format!("#[{attribute}] does not accept options"),
        ));
    }
    let options = support::parse_options(args)?;
    let Some(Meta::List(bind)) = options.first() else {
        return Err(support::unsupported(
            &function.sig.ident,
            "use #[singleton(bind(key = dyn Trait))]",
        ));
    };
    if options.len() != 1 || !bind.path.is_ident("bind") {
        return Err(support::unsupported(
            bind,
            "use #[singleton(bind(key = dyn Trait))]",
        ));
    }
    if !function.sig.inputs.is_empty() {
        return Err(support::unsupported(
            bind,
            "trait bindings currently require a singleton with no constructor parameters",
        ));
    }
    let bindings =
        bind.parse_args_with(Punctuated::<Binding, Token![,]>::parse_separated_nonempty)?;
    Ok(bindings.into_iter().collect())
}

struct Dep {
    name: syn::LitStr,
    service_ty: Type,
    kind: DepKind,
    ownership: DepOwnership,
    full_ty: Type,
}

#[derive(Clone, Copy)]
pub(crate) enum DepKind {
    Required,
    Optional,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum DepOwnership {
    Owned,
    Shared,
}

pub(crate) fn dependency_kind(ty: &Type) -> Result<(DepKind, Type, DepOwnership)> {
    let (kind, inner) = if let Some(option_inner) = option_inner(ty) {
        (DepKind::Optional, option_inner.clone())
    } else {
        (DepKind::Required, ty.clone())
    };
    let (service_ty, ownership) = match arc_inner(&inner) {
        ArcClassification::Shared(arc_inner) => (arc_inner.clone(), DepOwnership::Shared),
        ArcClassification::NotArc => (inner.clone(), DepOwnership::Owned),
        ArcClassification::Unsupported(span) => {
            return Err(support::unsupported(
                span,
                "shared dependencies must use std::sync::Arc, alloc::sync::Arc, sync::Arc, or Arc (an alias of std::sync::Arc); other spellings are unsupported",
            ));
        }
    };
    if ownership == DepOwnership::Owned && is_dyn_trait(&service_ty) {
        return Err(support::unsupported(
            &service_ty,
            "trait dependencies must use a shared Arc<dyn Trait> type",
        ));
    }
    Ok((kind, service_ty, ownership))
}

enum ArcClassification<'a> {
    Shared(&'a Type),
    NotArc,
    Unsupported(&'a syn::Ident),
}

mod type_classify;

use type_classify::{arc_inner, option_inner, result_error_type, result_success_type};

fn is_input_marker(path: &syn::Path) -> bool {
    path.is_ident("arg")
        || path.is_ident("flag")
        || path.is_ident("args")
        || path.is_ident("globals")
        || path.is_ident("cancellation")
}

fn strip_markers(function: &mut ItemFn) {
    for argument in &mut function.sig.inputs {
        if let FnArg::Typed(argument) = argument {
            argument.attrs.retain(|attr| {
                !is_input_marker(attr.path())
                    && !attr
                        .path()
                        .segments
                        .last()
                        .is_some_and(|segment| segment.ident == "inject")
            });
        }
    }
}

/// Extracts `key = "…"` from `#[inject(key = "…")]`.
fn inject_key(attrs: &[syn::Attribute]) -> Option<String> {
    let attr = attrs.iter().find(|attr| {
        attr.path()
            .segments
            .last()
            .is_some_and(|segment| segment.ident == "inject")
    })?;
    let mut key = None;
    let _ = attr.parse_nested_meta(|meta| {
        if meta.path.is_ident("key") {
            let value: syn::LitStr = meta.value()?.parse()?;
            key = Some(value.value());
        }
        Ok(())
    });
    key
}
