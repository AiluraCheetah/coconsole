//! Expand a transient service constructor into a callable function and descriptor.

use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::{
    FnArg, Ident, ItemFn, Meta, Pat, Path, Result, ReturnType, Token, Type,
    parse::{Parse, ParseStream},
    punctuated::Punctuated,
};

use crate::support;
use crate::type_check::{require_explicit_type, ungroup, validate_signature};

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
        if matches!(ungroup(&input.ty), Type::Reference(_)) {
            return Err(support::unsupported(
                &input.ty,
                "borrowed service dependencies are unsupported; use an owned dependency type",
            ));
        }

        let raw = binding.ident.to_string();
        let declared = raw.strip_prefix("r#").unwrap_or(&raw);
        let (kind, service_ty, ownership) = dependency_kind(&input.ty)?;
        deps.push(Dep {
            name: syn::LitStr::new(declared, binding.ident.span()),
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
    let gates = conditional_attrs(&function.attrs)?;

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

    // Compiler-checked assertions for shared dependencies: every spelling that
    // we classify as Shared must actually be `::std::sync::Arc<Inner>` (or an
    // `Option` of it).  A shadowed or local `Arc` therefore fails to compile
    // instead of being silently recorded as Shared.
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

    let (invocation_ty, invocation_value, helper, erased_attach) = if sig.asyncness.is_some() {
        let future_ty: Type = syn::parse_quote!(
            ::core::pin::Pin<::std::boxed::Box<dyn ::core::future::Future<Output = #output>>>
        );
        let arg_tys = &dep_types;
        let arg_names = &dep_arg_names;
        let wrapper = format_ident!(
            "__coconsole_service_invoke_{}",
            name.to_string().trim_start_matches("r#"),
            span = name.span()
        );
        let ty = quote!(fn(#(#arg_tys),*) -> #future_ty);
        let value = quote!(#wrapper as fn(#(#arg_tys),*) -> #future_ty);
        let helper = quote! {
            #(#gates)*
            #[doc(hidden)]
            #[allow(non_snake_case)]
            #vis fn #wrapper(#(#arg_names: #arg_tys),*) -> #future_ty {
                ::std::boxed::Box::pin(#name(#(#arg_names),*))
            }
        };
        (ty, value, helper, TokenStream::new())
    } else if deps.is_empty() {
        let arg_tys = &dep_types;
        let ty = quote!(fn(#(#arg_tys),*) -> #output);
        let value = quote!(#name as fn(#(#arg_tys),*) -> #output);
        let erased_wrapper = erased_wrapper_name(&name);
        let helper = erased_invoker(
            &erased_wrapper,
            &name,
            &[],
            &dep_arg_names,
            &output,
            &facade,
            &gates,
        );
        let erased_attach = quote! {
            .with_erased_invoker(#erased_wrapper as #facade::__internal::ErasedServiceInvoker)
        };
        (ty, value, helper, erased_attach)
    } else {
        // Dependent constructor: wrap so dependencies are resolved lazily
        // through the frozen registry before the original constructor runs.
        let wrapper = format_ident!(
            "__coconsole_service_invoke_{}",
            name.to_string().trim_start_matches("r#"),
            span = name.span()
        );
        // Erased resolution does not name the target descriptor's
        // invocation shape, so dependencies that themselves declare
        // dependencies (or fail) resolve through the same path. The
        // registry parameter uses a hygienic name so a dependency bound
        // as `services` cannot shadow it; `services` stays the dep key.
        let registry = format_ident!("__coconsole_services", span = name.span());
        let resolve_call = |dep: &Dep| -> TokenStream {
            let dep_name = &dep.name;
            let service_ty = &dep.service_ty;
            let identity = quote! {
                #facade::__internal::ServiceIdentity::<#service_ty>::new(#dep_name)
            };
            match (dep.kind, dep.ownership, is_dyn_trait(service_ty)) {
                (DepKind::Required, DepOwnership::Owned, _) => {
                    quote!(#registry.resolve_transient_erased(#identity))
                }
                (DepKind::Required, DepOwnership::Shared, false) => {
                    quote!(#registry.resolve_singleton_erased(#identity))
                }
                (DepKind::Required, DepOwnership::Shared, true) => {
                    quote!(#registry.resolve_singleton_trait::<#service_ty>(#dep_name))
                }
                (DepKind::Optional, DepOwnership::Owned, _) => {
                    quote!(#registry.resolve_optional_transient_erased(#identity))
                }
                (DepKind::Optional, DepOwnership::Shared, false) => {
                    quote!(#registry.resolve_optional_singleton_erased(#identity))
                }
                (DepKind::Optional, DepOwnership::Shared, true) => {
                    quote!(#registry.resolve_optional_singleton_trait::<#service_ty>(#dep_name))
                }
            }
        };
        // The typed adapter propagates dependency failures instead of
        // panicking: resolution errors return as TypedInvokeError::Dependency
        // with the resolution failure erased the same way erased invocation
        // reports it, so optional dependencies keep absence-only `None`
        // semantics while registered failures propagate.
        let dep_resolves: Vec<TokenStream> = deps
            .iter()
            .zip(dep_arg_names.iter())
            .map(|(dep, arg_name)| {
                let call = resolve_call(dep);
                // Erased resolutions already carry ErasedConstructorError;
                // trait-binding resolutions carry ConstructorFailure and are
                // erased through the concrete helper. Neither path imposes
                // a Display bound on a dependency's constructor error type.
                let carried = if is_dyn_trait(&dep.service_ty) {
                    quote!(#facade::__internal::erase_trait_resolution_error(error))
                } else {
                    quote!(error)
                };
                let dep_name = &dep.name;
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
            })
            .collect();
        // The erased invoker propagates dependency failures as its boxed
        // error instead of panicking, so handler resolution surfaces them
        // as command errors before handler effects. The boxed payload
        // keeps the failing dependency key and the whole resolution
        // failure, matching the typed adapter's attributable failure.
        let erased_dep_resolves: Vec<TokenStream> = deps
            .iter()
            .zip(dep_arg_names.iter())
            .map(|(dep, arg_name)| {
                let call = resolve_call(dep);
                // Erased resolutions already carry ErasedConstructorError;
                // trait-binding resolutions carry ConstructorFailure and
                // are erased through the concrete helper, as on the typed
                // path. Neither path imposes a Display bound on a
                // dependency's constructor error type.
                let carried = if is_dyn_trait(&dep.service_ty) {
                    quote!(#facade::__internal::erase_trait_resolution_error(error))
                } else {
                    quote!(error)
                };
                let dep_name = &dep.name;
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
            })
            .collect();

        let error_ty = result_error_type(&output)
            .unwrap_or_else(|| syn::parse_quote!(::core::convert::Infallible));
        let constructor_call = quote!(#name(#(#dep_arg_names),*));
        let body = if result_success_type(&output).is_some() {
            quote! {
                match #constructor_call {
                    ::core::result::Result::Ok(value) => ::core::result::Result::Ok(value),
                    ::core::result::Result::Err(error) => ::core::result::Result::Err(
                        #facade::__internal::TypedInvokeError::Constructor(error),
                    ),
                }
            }
        } else {
            quote! { ::core::result::Result::Ok(#constructor_call) }
        };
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
        let erased_wrapper = erased_wrapper_name(&name);
        let erased_helper = erased_invoker(
            &erased_wrapper,
            &name,
            &erased_dep_resolves,
            &dep_arg_names,
            &output,
            &facade,
            &gates,
        );
        let helper = quote! {
            #(#gates)*
            #[doc(hidden)]
            #[allow(non_snake_case)]
            fn #wrapper(#registry: &#facade::FrozenServices) -> ::core::result::Result<
                #service_identity_ty,
                #facade::__internal::TypedInvokeError<#error_ty>,
            > {
                #(#dep_resolves)*
                #body
            }
            #erased_helper
        };
        let erased_attach = quote! {
            .with_erased_invoker(#erased_wrapper as #facade::__internal::ErasedServiceInvoker)
        };
        (ty, value, helper, erased_attach)
    };

    let bind = if bindings.is_empty() {
        TokenStream::new()
    } else {
        let entries = bindings.iter().map(|binding| {
            let raw = binding.name.to_string();
            let name = syn::LitStr::new(raw.trim_start_matches("r#"), binding.name.span());
            let object = &binding.object;
            quote! {
                #facade::__internal::generated_binding(#name, #service_name, ::std::any::TypeId::of::<#object>(), || {
                    #facade::__internal::erase_binding::<#object>(|services| {
                        use #facade::__internal::CaptureConstructorFailure as _;
                        // Capturing an `Infallible` failure is unreachable
                        // for infallible constructors; allow it here.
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
                    })
                })
            }
        });
        quote!(.with_generated_bindings(&[#(#entries),*]))
    };

    // Keep the original constructor callable.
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

/// Generate the erased sync invoker for one constructor.
///
/// Dependencies arrive already resolved through the frozen registry by the
/// caller; a syntactic `Result<T, E>` output boxes the success value or a
/// distinct constructor-error payload. The payload preserves the error
/// itself as a boxed standard error when `E` converts into
/// `Box<dyn Error + Send + Sync>`, its `Display` message when it only
/// implements `Display`, and otherwise compiles without any bound on `E`
/// with a generic message, so typed declarations accept any error type.
/// Dependency failures propagate as dependency errors, never panics.
fn erased_invoker(
    wrapper: &Ident,
    constructor: &Ident,
    dep_resolves: &[TokenStream],
    dep_arg_names: &[Ident],
    output: &Type,
    facade: &Path,
    gates: &[TokenStream],
) -> TokenStream {
    let call = quote!(#constructor(#(#dep_arg_names),*));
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
    let registry = format_ident!("__coconsole_services", span = constructor.span());
    quote! {
        #(#gates)*
        #[doc(hidden)]
        #[allow(non_snake_case, unused_variables)]
        fn #wrapper(
            #registry: &#facade::FrozenServices,
        ) -> ::core::result::Result<
            ::std::boxed::Box<dyn ::core::any::Any>,
            #facade::__internal::ErasedInvokeError,
        > {
            use #facade::__internal::EraseErrorMessage as _;
            use #facade::__internal::EraseErrorPayload as _;
            #(#dep_resolves)*
            #body
        }
    }
}

/// Compiler-checked assertion that a shared spelling really is std `Arc`.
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

/// Whether the (unwrapped) type is a `dyn Trait` trait object.
pub(crate) fn is_dyn_trait(ty: &Type) -> bool {
    matches!(ungroup(ty), Type::TraitObject(object) if object.dyn_token.is_some())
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
    if function.sig.asyncness.is_some() || !function.sig.inputs.is_empty() {
        return Err(support::unsupported(
            bind,
            "trait bindings currently require a synchronous singleton with no constructor parameters",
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

fn arc_inner(ty: &Type) -> ArcClassification<'_> {
    let Type::Path(path) = ungroup(ty) else {
        return ArcClassification::NotArc;
    };
    if path.qself.is_some() {
        return ArcClassification::NotArc;
    }
    let segment = match path.path.segments.last() {
        Some(segment) => segment,
        None => return ArcClassification::NotArc,
    };
    if segment.ident != "Arc" {
        return ArcClassification::NotArc;
    }
    let syn::PathArguments::AngleBracketed(args) = &segment.arguments else {
        return ArcClassification::NotArc;
    };
    if args.args.len() != 1 {
        return ArcClassification::NotArc;
    }
    let inner = match args.args.first() {
        Some(syn::GenericArgument::Type(inner)) => inner,
        _ => return ArcClassification::NotArc,
    };
    let segments = &path.path.segments;
    let fully_qualified = segments.len() == 3
        && (segments[0].ident == "std" || segments[0].ident == "alloc")
        && segments[1].ident == "sync"
        && segments[2].ident == "Arc";
    // Genuine standard paths are trusted.
    if fully_qualified {
        return ArcClassification::Shared(inner);
    }
    // `sync::Arc` resolves to std::sync::Arc when `use std::sync;` is in
    // scope; `Arc` resolves when `use std::sync::Arc;` is in scope.  Both are
    // classified as shared and verified at compile time by the generated
    // assertion below, so a shadowed or local Arc is diagnosed instead of
    // silently marked Shared.
    let shorthand =
        (segments.len() == 2 && segments[0].ident == "sync" && segments[1].ident == "Arc")
            || (segments.len() == 1 && segments[0].ident == "Arc");
    if shorthand {
        return ArcClassification::Shared(inner);
    }
    ArcClassification::Unsupported(&segment.ident)
}

fn option_inner(ty: &Type) -> Option<&Type> {
    let Type::Path(path) = ungroup(ty) else {
        return None;
    };
    if path.qself.is_some() {
        return None;
    }
    let segment = path.path.segments.last()?;
    if segment.ident != "Option" {
        return None;
    }
    let syn::PathArguments::AngleBracketed(args) = &segment.arguments else {
        return None;
    };
    if args.args.len() != 1 {
        return None;
    }
    let syn::GenericArgument::Type(inner) = args.args.first()? else {
        return None;
    };
    // Accept Option<T>, std::option::Option<T>, core::option::Option<T>.
    let segments = &path.path.segments;
    let is_option = segments.len() == 1
        || (segments.len() == 3
            && (segments[0].ident == "std" || segments[0].ident == "core")
            && segments[1].ident == "option"
            && segments[2].ident == "Option");
    is_option.then_some(inner)
}

/// Extracts `T` from `Result<T, E>` (or std/core qualified) for service identity.
///
/// A fallible constructor returns `Result<T, E>` but the service identity is
/// the successful output `T`; resolution propagates the constructor error.
fn result_success_type(ty: &Type) -> Option<Type> {
    result_parts(ty).map(|(ok, _)| ok)
}

/// Extracts `E` from `Result<T, E>` (or std/core qualified), if present.
fn result_error_type(ty: &Type) -> Option<Type> {
    result_parts(ty).map(|(_, error)| error)
}

fn result_parts(ty: &Type) -> Option<(Type, Type)> {
    let Type::Path(path) = ungroup(ty) else {
        return None;
    };
    if path.qself.is_some() {
        return None;
    }
    let segment = path.path.segments.last()?;
    if segment.ident != "Result" {
        return None;
    }
    let syn::PathArguments::AngleBracketed(args) = &segment.arguments else {
        return None;
    };
    let mut iter = args.args.iter();
    let ok = match iter.next()? {
        syn::GenericArgument::Type(ty) => ty.clone(),
        _ => return None,
    };
    // Require an explicit error type argument.
    let error = match iter.next()? {
        syn::GenericArgument::Type(ty) => ty.clone(),
        _ => return None,
    };
    if iter.next().is_some() {
        return None;
    }
    let segments = &path.path.segments;
    let is_result = segments.len() == 1
        || (segments.len() == 3
            && (segments[0].ident == "std" || segments[0].ident == "core")
            && segments[1].ident == "result"
            && segments[2].ident == "Result");
    is_result.then_some((ok, error))
}

fn is_input_marker(path: &syn::Path) -> bool {
    path.is_ident("arg")
        || path.is_ident("flag")
        || path.is_ident("args")
        || path.is_ident("globals")
}

fn conditional_attrs(attrs: &[syn::Attribute]) -> Result<Vec<TokenStream>> {
    attrs
        .iter()
        .filter_map(|attr| conditional_meta(&attr.meta).transpose())
        .map(|meta| meta.map(|meta| quote!(#[#meta])))
        .collect()
}

fn conditional_meta(meta: &syn::Meta) -> Result<Option<TokenStream>> {
    if meta.path().is_ident("cfg") {
        return Ok(Some(quote!(#meta)));
    }
    let syn::Meta::List(list) = meta else {
        return Ok(None);
    };
    if !list.path.is_ident("cfg_attr") {
        return Ok(None);
    }
    let items = support::parse_options(list.tokens.clone())?;
    let mut items = items.iter();
    let Some(condition) = items.next() else {
        return Ok(None);
    };
    let nested: Vec<_> = items
        .filter_map(|item| conditional_meta(item).transpose())
        .collect::<Result<_>>()?;
    Ok((!nested.is_empty()).then(|| quote!(cfg_attr(#condition, #(#nested),*))))
}

fn strip_markers(function: &mut ItemFn) {
    for argument in &mut function.sig.inputs {
        if let FnArg::Typed(argument) = argument {
            argument.attrs.retain(|attr| !is_input_marker(attr.path()));
        }
    }
}
