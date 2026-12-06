use proc_macro::TokenStream;
use quote::quote;
use syn::{ItemFn, Result, parse_macro_input};

#[path = "../../../../src/support.rs"]
mod support;

#[proc_macro_attribute]
pub fn probe(args: TokenStream, item: TokenStream) -> TokenStream {
    let function = parse_macro_input!(item as ItemFn);
    expand(args.into(), function)
        .unwrap_or_else(|error| error.into_compile_error())
        .into()
}

fn expand(args: proc_macro2::TokenStream, function: ItemFn) -> Result<proc_macro2::TokenStream> {
    for option in support::parse_options(args)? {
        if !matches!(&option, syn::Meta::Path(path) if path.is_ident("check")) {
            return Err(support::unsupported(&option, "unsupported probe option"));
        }
    }
    let facade = support::facade_path(function.sig.ident.span())?;
    Ok(quote! {
        #function
        const _: fn() = || {
            let _: ::core::option::Option<#facade::__internal::ExecutionMode> = None;
        };
    })
}
