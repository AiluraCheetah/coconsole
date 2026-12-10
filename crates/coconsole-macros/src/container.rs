//! Container attributes that generate a module's `register_all` from
//! the item attributes already declared inside it, plus the `app!`
//! composition entry macro.

use proc_macro::TokenStream;
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::{Attribute, Ident, Item, ItemMod};

use crate::support;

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
    let expanded = expand_container_inner(args, item, wanted, kind);
    expanded
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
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
    let generated: Item = match kind {
        ContainerKind::Services => syn::parse_quote! {
            pub fn register_all(
                services: &mut #facade::Services,
            ) -> Result<(), #facade::ServiceRegistrationError> {
                #(services.register(#names::SERVICE)?;)*
                Ok(())
            }
        },
        ContainerKind::Commands => syn::parse_quote! {
            pub fn register_all(commands: &mut #facade::Commands) {
                #(commands.register(#names::COMMAND);)*
            }
        },
        ContainerKind::Hooks => syn::parse_quote! {
            pub fn register_all(hooks: &mut #facade::Hooks) {
                #(hooks.register(#names::HOOK);)*
            }
        },
    };
    Ok(with_generated(item_mod, generated))
}
