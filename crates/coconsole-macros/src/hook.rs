//! Expand a lifecycle hook attribute into a preserved function and descriptor.
//!
//! The supported signature is deliberately the evidenced subset shared with
//! commands and services: a sync or async function taking no parameters, or
//! owned dependency parameters only (no CLI markers, no borrowed parameters)
//! plus at most one `#[cancellation]` token parameter, returning
//! `Result<(), CommandError>`. The generated erased adapter resolves
//! dependency parameters from the frozen service registry and hands the
//! invocation's cancellation token to a `#[cancellation]` parameter; the
//! execution context itself stays dispatcher-owned and is never passed to
//! hooks.

use proc_macro2::TokenStream;
use quote::{format_ident, quote, quote_spanned};
use syn::{
    FnArg, GenericArgument, Ident, Item, ItemFn, LitStr, Pat, Path, PathArguments, ReturnType, Type,
};

use crate::inputs;
use crate::service::{DepKind, DepOwnership, dependency_kind, is_dyn_trait, shared_assertion};
use crate::support;

pub(crate) fn expand_item(
    args: TokenStream,
    item: Item,
    attribute: &str,
) -> syn::Result<TokenStream> {
    match item {
        Item::Fn(function) => expand(args, function, attribute),
        other => Err(support::unsupported(
            &other,
            &format!("#[{attribute}] requires a hook function"),
        )),
    }
}

fn expand(args: TokenStream, mut function: ItemFn, attribute: &str) -> syn::Result<TokenStream> {
    if let Some(token) = args.into_iter().next() {
        return Err(syn::Error::new(
            token.span(),
            format!("#[{attribute}] does not accept options"),
        ));
    }
    if let Some(activation) = function
        .attrs
        .iter()
        .find(|attr| activates_hook(attr.path()))
    {
        return Err(support::unsupported(
            activation,
            "lifecycle hooks may have only one #[before], #[after], #[finally], or #[command] activation",
        ));
    }

    let sig = &function.sig;
    let name = sig.ident.clone();
    let vis = function.vis.clone();
    let facade = support::facade_path(name.span())?;
    let (params, output, infallible) = analyze(sig, &facade)?;
    let asynchronous = sig.asyncness.is_some();
    // The preserved function must not carry the marker into Rust: like
    // command input markers, `#[cancellation]` is consumed by expansion.
    for argument in &mut function.sig.inputs {
        if let FnArg::Typed(argument) = argument {
            argument
                .attrs
                .retain(|attr| !attr.path().is_ident("cancellation"));
        }
    }
    let param_types: Vec<&Type> = params.iter().map(|parameter| &parameter.ty).collect();

    let raw = name.to_string();
    let declared = syn::LitStr::new(raw.strip_prefix("r#").unwrap_or(&raw), name.span());
    let variant = format_ident!(
        "{}",
        match attribute {
            "before" => "Before",
            "after" => "After",
            "finally" => "Finally",
            _ => unreachable!("hook attributes are before, after, and finally"),
        }
    );
    let kind: syn::Path = syn::parse_quote!(#facade::__internal::HookKind::#variant);
    let (hook, invoker, callable, mode) = if asynchronous {
        (
            quote!(AsyncHook),
            quote!(AsyncInvoker),
            quote!(::core::ops::AsyncFn),
            quote!(Async),
        )
    } else {
        (
            quote!(SyncHook),
            quote!(SyncInvoker),
            quote!(::core::ops::Fn),
            quote!(Sync),
        )
    };
    let metadata = quote! {
        #facade::__internal::HookMetadata::new(#declared, #kind)
    };
    let method = format_ident!("__typed", span = name.span());
    // Infallible hooks (no return value) keep the
    // typed-descriptor contract by wrapping the plain function in a
    // closure that discards `()` into `Ok(())`.
    let invoker_arg = if infallible {
        let names: Vec<&Ident> = params.iter().map(|parameter| &parameter.name).collect();
        if asynchronous {
            quote!(async |#(#names),*| {
                #name(#(#names),*).await;
                ::core::result::Result::<(), #facade::__internal::CommandError>::Ok(())
            })
        } else {
            quote!(|#(#names),*| {
                #name(#(#names),*);
                ::core::result::Result::<(), #facade::__internal::CommandError>::Ok(())
            })
        }
    } else {
        quote!(#name)
    };
    let typed = quote_spanned! {name.span()=>
        pub const fn #method(&self) -> #facade::__internal::#hook<
            #facade::__internal::HookMetadata<'static>,
            impl #callable(#(#param_types),*) -> #output + ::core::marker::Copy,
        > {
            #facade::__internal::#hook::new(
                #facade::__internal::HookDeclaration::new(const { #metadata }),
                #facade::__internal::#invoker::new(#invoker_arg),
            )
        }
    };
    let gates = support::conditional_attrs(&function.attrs)?;
    let adapter = adapter(&params, &facade, &name, &declared, asynchronous, infallible)?;
    let (sync_slot, async_slot) = if asynchronous {
        (quote!(None), quote!(Some(Declaration::__invoke_async)))
    } else {
        (quote!(Some(Declaration::__invoke_sync)), quote!(None))
    };

    Ok(quote! {
        #function

        #(#gates)*
        #vis mod #name {
            /// The typed declaration produced by the lifecycle hook attribute.
            pub const HOOK: #facade::__internal::HookDescriptor<Declaration> =
                #facade::__internal::generated_hook(
                    Declaration { _private: () },
                    |declaration| *declaration.__typed().declaration().meta(),
                    #sync_slot,
                    #async_slot,
                    #facade::__internal::ExecutionMode::#mode,
                );

            #[doc(hidden)]
            pub struct Declaration {
                _private: (),
            }
        }

        #(#gates)*
        impl #name::Declaration {
            #[doc(hidden)]
            #typed

            #adapter
        }
    })
}

/// Generate the erased adapter for one hook. Resolution mirrors the command
/// injection paths (`inputs::adapter_impl`): each dependency parameter is
/// classified by `service::dependency_kind`, resolved from the frozen
/// registry by parameter-name identity, and a sync hook additionally runs
/// the same sync-handler precheck commands run before any service is
/// constructed. A `#[cancellation]` parameter instead receives a clone of
/// the adapter's token argument and never enters registry resolution or
/// the sync precheck. No invocation or context is passed
/// (see S7 in `odd/tasks/generated-lifecycle-hook-adapters.md`).
fn adapter(
    params: &[HookParameter],
    facade: &Path,
    handler: &Ident,
    handler_name: &LitStr,
    asynchronous: bool,
    infallible: bool,
) -> syn::Result<TokenStream> {
    let services = inputs::fresh_local("services");
    let cancellation = inputs::fresh_local("cancellation");
    let found = inputs::fresh_local("services_found");
    let mut assertions = Vec::new();
    let mut resolutions = Vec::new();
    let mut locals: Vec<TokenStream> = Vec::new();
    let mut roots = Vec::new();
    for (
        index,
        HookParameter {
            name: param_name,
            ty: full_ty,
            cancellation: is_cancellation,
        },
    ) in params.iter().enumerate()
    {
        if *is_cancellation {
            locals.push(quote!(#cancellation.clone()));
            continue;
        }
        let local = inputs::fresh_local(&format!("injected_{index}"));
        locals.push(quote!(#local));
        let (kind, service_ty, ownership) = dependency_kind(full_ty)?;
        let raw = param_name.to_string();
        let declared = raw.strip_prefix("r#").unwrap_or(&raw);
        let dep_name = LitStr::new(declared, param_name.span());
        roots.push(dep_name.clone());
        if ownership == DepOwnership::Shared {
            assertions.push(shared_assertion(full_ty, kind, &service_ty));
        }
        let identity = quote! {
            #facade::__internal::ServiceIdentity::<#service_ty>::new(#dep_name)
        };
        let map_err = if is_dyn_trait(&service_ty) {
            quote! {
                |error| #facade::__internal::resolve_service_error(
                    #facade::__internal::erase_trait_resolution_error(error),
                )
            }
        } else {
            quote! {
                |error| #facade::__internal::resolve_service_error(error)
            }
        };
        let (base, trait_bound) =
            inputs::dependency_base(kind, ownership, is_dyn_trait(&service_ty));
        let method = if asynchronous {
            format_ident!("{base}_async")
        } else {
            format_ident!("{base}")
        };
        let await_suffix = if asynchronous {
            quote!(.await)
        } else {
            TokenStream::new()
        };
        let args = if trait_bound {
            quote!(::<#service_ty>(#dep_name))
        } else {
            quote!((#identity))
        };
        let call = quote!(.#method #args #await_suffix);
        let resolve = match kind {
            DepKind::Required => quote! {
                let #local: #full_ty = #services
                    .ok_or_else(|| #facade::__internal::missing_service_registry(#dep_name))?
                    #call
                    .map_err(#map_err)?;
            },
            DepKind::Optional => quote! {
                let #local: #full_ty = match #services {
                    ::core::option::Option::Some(#found) => #found
                        #call
                        .map_err(#map_err)?,
                    ::core::option::Option::None => ::core::option::Option::None,
                };
            },
        };
        resolutions.push(resolve);
    }

    // Infallible hooks return `()`; wrap the
    // call so the adapter still yields `Result<(), CommandError>`.
    let call = quote!(#handler(#(#locals),*));
    let ok_unit = quote!(::core::result::Result::<(), #facade::__internal::CommandError>::Ok(()));
    let tail = match (asynchronous, infallible) {
        (true, true) => quote!({ #call.await; #ok_unit }),
        (true, false) => quote!(#call.await),
        (false, true) => quote!({ #call; #ok_unit }),
        (false, false) => call,
    };
    let result = quote! {
        ::core::result::Result<(), #facade::__internal::CommandError>
    };
    if asynchronous {
        return Ok(quote_spanned! {handler.span()=>
            #[doc(hidden)]
            pub fn __invoke_async<'a>(
                #services: ::core::option::Option<&'a #facade::__internal::FrozenServices>,
                #cancellation: #facade::__internal::CancellationToken,
            ) -> ::core::pin::Pin<::std::boxed::Box<dyn ::core::future::Future<
                Output = #result,
            > + ::core::marker::Send + 'a>> {
                ::std::boxed::Box::pin(async move {
                    #(#assertions)*
                    #(#resolutions)*
                    #tail
                })
            }
        });
    }

    let sync_precheck = if roots.is_empty() {
        TokenStream::new()
    } else {
        quote! {
            #facade::__internal::validate_sync_handler(
                #services,
                #handler_name,
                &[#(#roots),*],
            )?;
        }
    };
    Ok(quote_spanned! {handler.span()=>
        #[doc(hidden)]
        pub fn __invoke_sync(
            #services: ::core::option::Option<&#facade::__internal::FrozenServices>,
            #cancellation: #facade::__internal::CancellationToken,
        ) -> #result {
            #(#assertions)*
            #sync_precheck
            #(#resolutions)*
            #tail
        }
    })
}

fn activates_hook(path: &Path) -> bool {
    path.segments.last().is_some_and(|segment| {
        segment.ident == "before"
            || segment.ident == "after"
            || segment.ident == "finally"
            || segment.ident == "command"
    })
}

/// One analyzed hook parameter: an owned dependency parameter, or the
/// single `#[cancellation]` token parameter.
struct HookParameter {
    name: Ident,
    ty: Type,
    cancellation: bool,
}

type HookAnalysis = (Vec<HookParameter>, Type, bool);

fn analyze(sig: &syn::Signature, facade: &Path) -> syn::Result<HookAnalysis> {
    // Variadic is checked first: a C-variadic hook must also be unsafe and
    // extern "C", so the safety/ABI diagnostics would otherwise shadow it.
    if let Some(variadic) = &sig.variadic {
        return Err(support::unsupported(
            variadic,
            "lifecycle hooks cannot be variadic",
        ));
    }
    if let syn::Safety::Unsafe(unsafety) = &sig.safety {
        return Err(support::unsupported(
            unsafety,
            "lifecycle hooks cannot be unsafe",
        ));
    }
    if let Some(constness) = &sig.constness {
        return Err(support::unsupported(
            constness,
            "lifecycle hooks cannot be const functions",
        ));
    }
    if let Some(abi) = &sig.abi {
        return Err(support::unsupported(
            abi,
            "lifecycle hooks cannot declare an explicit ABI",
        ));
    }
    if !sig.generics.params.is_empty() {
        return Err(support::unsupported(
            &sig.generics,
            "lifecycle hooks cannot declare generic parameters",
        ));
    }
    if let Some(clause) = &sig.generics.where_clause {
        return Err(support::unsupported(
            clause,
            "lifecycle hooks cannot have a where clause",
        ));
    }
    let mut params = Vec::new();
    let mut cancellation_seen = false;
    for input in &sig.inputs {
        let FnArg::Typed(input) = input else {
            return Err(support::unsupported(
                input,
                "lifecycle hooks cannot take a self receiver",
            ));
        };
        let Pat::Ident(binding) = input.pat.as_ref() else {
            return Err(support::unsupported(
                &input.pat,
                "use a named hook parameter without destructuring",
            ));
        };
        if binding.by_ref.is_some() || binding.subpat.is_some() {
            return Err(support::unsupported(
                &input.pat,
                "use a plain or mutable hook parameter name",
            ));
        }
        let mut is_cancellation = false;
        if let Some(marker) = input
            .attrs
            .iter()
            .find(|attr| attr.path().is_ident("cancellation"))
        {
            if !matches!(marker.meta, syn::Meta::Path(_)) {
                return Err(support::unsupported(
                    marker,
                    "use bare #[cancellation] for the invocation cancellation token",
                ));
            }
            if cancellation_seen {
                return Err(support::unsupported(
                    marker,
                    "declare only one #[cancellation] parameter",
                ));
            }
            if !crate::signature::is_cancellation_token_type(&input.ty) {
                return Err(support::unsupported(
                    &input.ty,
                    "the #[cancellation] hook parameter must be a CancellationToken",
                ));
            }
            cancellation_seen = true;
            is_cancellation = true;
        }
        if let Some(marker) = input.attrs.iter().find(|attr| is_input_marker(attr.path())) {
            return Err(support::unsupported(
                marker,
                "lifecycle hooks do not accept command input markers; declare only owned hook parameters",
            ));
        }
        if let Some(attr) = input
            .attrs
            .iter()
            .find(|attr| attr.path().is_ident("cfg") || attr.path().is_ident("cfg_attr"))
        {
            return Err(support::unsupported(
                attr,
                "conditional hook parameters are not supported",
            ));
        }
        require_explicit_hook_type(&input.ty)?;
        if matches!(support::ungroup(&input.ty), Type::Reference(_)) {
            return Err(support::unsupported(
                &input.ty,
                "borrowed hook parameters are unsupported; use an owned parameter type",
            ));
        }
        params.push(HookParameter {
            name: binding.ident.clone(),
            ty: (*input.ty).clone(),
            cancellation: is_cancellation,
        });
    }

    // `()`/absent returns are infallible hooks;
    // the typed descriptor still exposes the Result contract.
    let synthesized: Type =
        syn::parse_quote!(::core::result::Result<(), #facade::__internal::CommandError>);
    let (output, infallible) = match &sig.output {
        ReturnType::Default => (synthesized, true),
        ReturnType::Type(_, ty) if is_unit_type(ty) => (synthesized, true),
        ReturnType::Type(_, ty) if is_hook_result(ty) => ((**ty).clone(), false),
        ReturnType::Type(_, ty) => {
            return Err(support::unsupported(
                ty.as_ref(),
                "lifecycle hooks must return Result<(), CommandError>",
            ));
        }
    };
    Ok((params, output, infallible))
}

fn is_input_marker(path: &Path) -> bool {
    path.segments.last().is_some_and(|segment| {
        segment.ident == "arg"
            || segment.ident == "flag"
            || segment.ident == "args"
            || segment.ident == "globals"
    })
}

fn is_unit_type(ty: &Type) -> bool {
    matches!(support::ungroup(ty), Type::Tuple(tuple) if tuple.elems.is_empty())
}

fn is_hook_result(ty: &Type) -> bool {
    let Type::Path(ty_path) = support::ungroup(ty) else {
        return false;
    };
    if ty_path.qself.is_some() {
        return false;
    }
    let Some(segment) = ty_path.path.segments.last() else {
        return false;
    };
    if segment.ident != "Result" {
        return false;
    }
    let PathArguments::AngleBracketed(args) = &segment.arguments else {
        return false;
    };
    if args.args.len() != 2 {
        return false;
    }
    let mut args = args.args.iter();
    let unit_ok = matches!(
        args.next(),
        Some(GenericArgument::Type(Type::Tuple(tuple))) if tuple.elems.is_empty()
    );
    let error_ok = matches!(
        args.next(),
        Some(GenericArgument::Type(Type::Path(err)))
            if err.qself.is_none()
                && err
                    .path
                    .segments
                    .last()
                    .is_some_and(|last| last.ident == "CommandError")
    );
    unit_ok && error_ok
}

/// Hook-worded counterpart of the service explicit-type check. The wording
/// is part of each attribute's diagnostic contract, so it cannot reuse the
/// command- or service-worded helpers.
fn require_explicit_hook_type(ty: &Type) -> syn::Result<()> {
    match support::ungroup(ty) {
        Type::ImplTrait(_) | Type::Infer(_) | Type::Macro(_) | Type::Verbatim(_) => {
            Err(support::unsupported(
                ty,
                "lifecycle hooks need an explicit type; opaque, inferred and macro types are unsupported",
            ))
        }
        Type::Array(t) => require_explicit_hook_type(&t.elem),
        Type::FnPtr(t) => {
            for input in &t.inputs {
                require_explicit_hook_type(&input.ty)?;
            }
            if let ReturnType::Type(_, ret) = &t.output {
                require_explicit_hook_type(ret)?;
            }
            Ok(())
        }
        Type::Paren(t) => require_explicit_hook_type(&t.elem),
        Type::Path(t) => {
            if let Some(qself) = &t.qself {
                require_explicit_hook_type(&qself.ty)?;
            }
            for segment in &t.path.segments {
                match &segment.arguments {
                    PathArguments::None => {}
                    PathArguments::AngleBracketed(args) => {
                        for arg in &args.args {
                            if let GenericArgument::Type(inner) = arg {
                                require_explicit_hook_type(inner)?;
                            }
                        }
                    }
                    PathArguments::Parenthesized(args) => {
                        for input in &args.inputs {
                            require_explicit_hook_type(&input.ty)?;
                        }
                        if let ReturnType::Type(_, ret) = &args.output {
                            require_explicit_hook_type(ret)?;
                        }
                    }
                }
            }
            Ok(())
        }
        Type::Ptr(t) => require_explicit_hook_type(&t.elem),
        Type::Reference(t) => require_explicit_hook_type(&t.elem),
        Type::Slice(t) => require_explicit_hook_type(&t.elem),
        Type::Tuple(t) => {
            for elem in &t.elems {
                require_explicit_hook_type(elem)?;
            }
            Ok(())
        }
        Type::TraitObject(t) => {
            for bound in &t.bounds {
                if let syn::TypeParamBound::Trait(bound) = bound {
                    for segment in &bound.path.segments {
                        if let PathArguments::AngleBracketed(args) = &segment.arguments {
                            for arg in &args.args {
                                if let GenericArgument::Type(inner) = arg {
                                    require_explicit_hook_type(inner)?;
                                }
                            }
                        }
                    }
                }
            }
            Ok(())
        }
        _ => Ok(()),
    }
}
