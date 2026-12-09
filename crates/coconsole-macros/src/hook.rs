//! Expand a lifecycle hook attribute into a preserved function and descriptor.
//!
//! The supported signature is deliberately the evidenced subset shared with
//! commands and services: a sync or async function taking no parameters, or
//! owned dependency parameters only (no CLI markers, no borrowed parameters),
//! returning `Result<(), CommandError>`. Adapter inputs beyond that subset
//! are deferred to the adapter issue (#205) and must not be smuggled in here.

use proc_macro2::TokenStream;
use quote::{format_ident, quote, quote_spanned};
use syn::{FnArg, GenericArgument, Item, ItemFn, Pat, Path, PathArguments, ReturnType, Type};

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

fn expand(args: TokenStream, function: ItemFn, attribute: &str) -> syn::Result<TokenStream> {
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
    let (param_types, output) = analyze(sig)?;
    let facade = support::facade_path(name.span())?;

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
    let (hook, invoker, callable, mode) = if sig.asyncness.is_some() {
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
    let typed = quote_spanned! {name.span()=>
        pub const fn #method(&self) -> #facade::__internal::#hook<
            #facade::__internal::HookMetadata<'static>,
            impl #callable(#(#param_types),*) -> #output + ::core::marker::Copy,
        > {
            #facade::__internal::#hook::new(
                #facade::__internal::HookDeclaration::new(const { #metadata }),
                #facade::__internal::#invoker::new(#name),
            )
        }
    };
    let gates = support::conditional_attrs(&function.attrs)?;

    Ok(quote! {
        #function

        #(#gates)*
        #vis mod #name {
            /// The typed declaration produced by the lifecycle hook attribute.
            pub const HOOK: #facade::__internal::HookDescriptor<Declaration> =
                #facade::__internal::generated_hook(
                    Declaration { _private: () },
                    |declaration| *declaration.__typed().declaration().meta(),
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

fn analyze(sig: &syn::Signature) -> syn::Result<(Vec<Type>, Type)> {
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
    let mut param_types = Vec::new();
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
        param_types.push((*input.ty).clone());
    }

    let output = match &sig.output {
        ReturnType::Default => {
            return Err(support::unsupported(
                &sig.ident,
                "lifecycle hooks must return Result<(), CommandError>",
            ));
        }
        ReturnType::Type(_, ty) if is_hook_result(ty) => (**ty).clone(),
        ReturnType::Type(_, ty) => {
            return Err(support::unsupported(
                ty.as_ref(),
                "lifecycle hooks must return Result<(), CommandError>",
            ));
        }
    };
    Ok((param_types, output))
}

fn is_input_marker(path: &Path) -> bool {
    path.segments.last().is_some_and(|segment| {
        segment.ident == "arg"
            || segment.ident == "flag"
            || segment.ident == "args"
            || segment.ident == "globals"
    })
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
