//! Composition attributes that generate a module's `register_all` from
//! the item attributes already declared inside it. The `app!` and
//! `compose_*` entry macros live in the `app`/`compose` submodules.

use proc_macro::TokenStream;
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::parse::ParseStream;
use syn::{Attribute, Ident, Item, ItemMod, Path, Token};

use crate::support;

mod app;
mod compose;

pub use self::app::app;
pub use self::compose::{compose_hooks, compose_services};

fn last_segment(attr: &Attribute) -> Option<String> {
    attr.path()
        .segments
        .last()
        .map(|segment| segment.ident.to_string())
}

fn collect(item: TokenStream2, wanted: &[&str]) -> syn::Result<(ItemMod, Vec<Ident>)> {
    let item_mod: ItemMod = syn::parse2(item)?;
    let Some((_, items)) = &item_mod.content else {
        return Err(syn::Error::new(
            item_mod.ident.span(),
            "container attribute requires an inline module body",
        ));
    };
    let mut names = Vec::new();
    for item in items {
        if let Item::Fn(function) = item
            && function
                .attrs
                .iter()
                .any(|attr| last_segment(attr).is_some_and(|s| wanted.contains(&s.as_str())))
        {
            names.push(function.sig.ident.clone());
        }
    }
    Ok((item_mod, names))
}

fn with_generated(item_mod: ItemMod, generated: Item) -> TokenStream2 {
    let ItemMod {
        attrs,
        vis,
        unsafety,
        mod_token,
        ident,
        content,
        semi,
    } = item_mod;
    let (_, mut items) = content.expect("checked by collect");
    items.push(generated);
    quote! {
        #(#attrs)*
        #vis #unsafety #mod_token #ident {
            #(#items)*
        }
        #semi
    }
}

/// Parses a comma-separated path list; entry grammars wrap this for
/// their bracketed (`app!`) and bare (`compose_*`) forms.
pub(super) fn parse_comma_paths(input: ParseStream) -> syn::Result<Vec<Path>> {
    let mut paths = Vec::new();
    while !input.is_empty() {
        paths.push(input.parse::<Path>()?);
        if input.peek(Token![,]) {
            input.parse::<Token![,]>()?;
        } else {
            break;
        }
    }
    Ok(paths)
}

/// Turns one expansion result into the macro output token stream.
fn finish(expanded: syn::Result<TokenStream2>) -> TokenStream {
    expanded
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

pub fn services(args: TokenStream, item: TokenStream) -> TokenStream {
    expand_container(
        args,
        item,
        &["service", "singleton"],
        ContainerKind::Services,
    )
}

pub fn commands(args: TokenStream, item: TokenStream) -> TokenStream {
    expand_container(args, item, &["command"], ContainerKind::Commands)
}

pub fn hooks(args: TokenStream, item: TokenStream) -> TokenStream {
    expand_container(
        args,
        item,
        &["before", "after", "finally"],
        ContainerKind::Hooks,
    )
}

#[derive(Clone, Copy)]
enum ContainerKind {
    Services,
    Commands,
    Hooks,
}

fn expand_container(
    args: TokenStream,
    item: TokenStream,
    wanted: &[&str],
    kind: ContainerKind,
) -> TokenStream {
    finish(expand_container_inner(args, item, wanted, kind))
}

fn expand_container_inner(
    args: TokenStream,
    item: TokenStream,
    wanted: &[&str],
    kind: ContainerKind,
) -> syn::Result<TokenStream2> {
    if !args.is_empty() {
        return Err(syn::Error::new(
            proc_macro2::Span::call_site(),
            "container attributes take no arguments",
        ));
    }
    let (item_mod, names) = collect(item.into(), wanted)?;
    let facade = support::facade_path(item_mod.ident.span())?;
    // (parameter, registry type, return type, companion const, `?` tail)
    let (param, registry_ty, return_ty, companion, question) = match kind {
        ContainerKind::Services => (
            syn::Ident::new("services", proc_macro2::Span::call_site()),
            quote!(#facade::Services),
            quote!(-> Result<(), #facade::ServiceRegistrationError>),
            syn::Ident::new("SERVICE", proc_macro2::Span::call_site()),
            quote!(?),
        ),
        ContainerKind::Commands => (
            syn::Ident::new("commands", proc_macro2::Span::call_site()),
            quote!(#facade::Commands),
            TokenStream2::new(),
            syn::Ident::new("COMMAND", proc_macro2::Span::call_site()),
            TokenStream2::new(),
        ),
        ContainerKind::Hooks => (
            syn::Ident::new("hooks", proc_macro2::Span::call_site()),
            quote!(#facade::Hooks),
            TokenStream2::new(),
            syn::Ident::new("HOOK", proc_macro2::Span::call_site()),
            TokenStream2::new(),
        ),
    };
    let tail = if matches!(kind, ContainerKind::Services) {
        quote!(Ok(()))
    } else {
        TokenStream2::new()
    };
    let generated: Item = syn::parse_quote! {
        pub fn register_all(#param: &mut #registry_ty) #return_ty {
            #(#param.register(#names::#companion)#question;)*
            #tail
        }
    };
    Ok(with_generated(item_mod, generated))
}
