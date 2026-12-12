//! Expands a lifecycle hook attribute into a preserved function and descriptor.
//!
//! The supported signature is the subset shared with
//! commands and services: a sync or async function taking no parameters, or
//! owned dependency parameters only (no CLI markers, no borrowed parameters)
//! plus at most one `#[cancellation]` token parameter, returning
//! `Result<(), CommandError>`. The generated erased adapter resolves
//! dependency parameters from the frozen service registry and hands the
//! invocation's cancellation token to a `#[cancellation]` parameter; the
//! execution context itself stays dispatcher-owned and is never passed to
//! hooks.

use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::{FnArg, Ident, Item, ItemFn, Type};

use crate::{descriptor, support};

mod adapter;
mod analyze;

use adapter::adapter;
use analyze::{activates_hook, analyze};

/// Expands a `#[before]`/`#[after]`/`#[finally]` hook into the preserved fn plus typed descriptor and erased adapter.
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
    let mode = if asynchronous {
        quote!(Async)
    } else {
        quote!(Sync)
    };
    let metadata: syn::Expr =
        syn::parse_quote!(#facade::__internal::HookMetadata::new(#declared, #kind));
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
    let typed = descriptor::emit(
        descriptor::Site {
            name: &method,
            visibility: &syn::parse_quote!(pub),
            receiver: true,
        },
        &facade,
        &descriptor::DescriptorSpec {
            kind: descriptor::DescriptorKind::Hook,
            metadata_type: &syn::parse_quote!(#facade::__internal::HookMetadata<'static>),
            metadata: &metadata,
            param_types: param_types.clone(),
            output: quote!(#output),
            invoker_arg,
        },
        asynchronous,
    );
    let gates = support::conditional_attrs(&function.attrs)?;
    let adapter = adapter(&params, &facade, &name, &declared, asynchronous, infallible)?;
    let (sync_slot, async_slot) = if asynchronous {
        (quote!(None), quote!(Some(Declaration::__invoke_async)))
    } else {
        (quote!(Some(Declaration::__invoke_sync)), quote!(None))
    };

    let head = quote! {
        /// The typed declaration produced by the lifecycle hook attribute.
        pub const HOOK: #facade::__internal::HookDescriptor<Declaration> =
            #facade::__internal::generated_hook(
                Declaration { _private: () },
                |declaration| *declaration.__typed().declaration().meta(),
                #sync_slot,
                #async_slot,
                #facade::__internal::ExecutionMode::#mode,
            );
    };
    let body = quote! {
        #[doc(hidden)]
        #typed

        #adapter
    };
    let companion = crate::companion::emit(&vis, &name, &gates, head, body);

    Ok(quote! {
        #function

        #companion
    })
}
