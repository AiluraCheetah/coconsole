//! Experimental adapter generator. It is not part of the production workspace.

use proc_macro::TokenStream;
use proc_macro_crate::{FoundCrate, crate_name};
use quote::quote;
use syn::{Error, FnArg, ItemFn, Pat, Type, parse_macro_input, spanned::Spanned};

const RUNTIME_PACKAGE: &str = "coconsole-poc-runtime";

#[proc_macro_attribute]
pub fn poc_command(args: TokenStream, input: TokenStream) -> TokenStream {
    dispatch(args, input, false)
}

/// Deliberate control: the otherwise identical expansion assumes the package's original name.
#[proc_macro_attribute]
pub fn fixed_path(args: TokenStream, input: TokenStream) -> TokenStream {
    dispatch(args, input, true)
}

fn dispatch(args: TokenStream, input: TokenStream, fixed: bool) -> TokenStream {
    let function = parse_macro_input!(input as ItemFn);
    let result = if args.is_empty() {
        expand(function, fixed)
    } else {
        Err(Error::new(
            function.sig.ident.span(),
            "this POC takes no attribute arguments",
        ))
    };
    result.unwrap_or_else(Error::into_compile_error).into()
}

fn expand(function: ItemFn, fixed: bool) -> syn::Result<proc_macro2::TokenStream> {
    let sig = &function.sig;
    let name = &sig.ident;
    let vis = &function.vis;
    if !sig.generics.params.is_empty() || sig.generics.where_clause.is_some() {
        return Err(Error::new(
            sig.generics.span(),
            "generic handlers are not supported",
        ));
    }
    if let Some(unsafe_token) = &sig.unsafety {
        return Err(Error::new(
            unsafe_token.span(),
            "unsafe handlers are not supported",
        ));
    }
    if sig.constness.is_some() || sig.abi.is_some() || sig.variadic.is_some() {
        return Err(Error::new(sig.span(), "expected an ordinary Rust function"));
    }
    let mut names = Vec::new();
    for parameter in &sig.inputs {
        let FnArg::Typed(parameter) = parameter else {
            return Err(Error::new(
                parameter.span(),
                "method receivers are not supported",
            ));
        };
        if matches!(parameter.ty.as_ref(), Type::Reference(_)) {
            return Err(Error::new(
                parameter.ty.span(),
                "borrowed parameters are not supported by this POC",
            ));
        }
        let Pat::Ident(ident) = parameter.pat.as_ref() else {
            return Err(Error::new(
                parameter.pat.span(),
                "expected a plain parameter identifier",
            ));
        };
        if ident.by_ref.is_some() || ident.mutability.is_some() || ident.subpat.is_some() {
            return Err(Error::new(
                ident.span(),
                "expected a plain parameter identifier",
            ));
        }
        names.push(&ident.ident);
    }

    let runtime = if fixed {
        quote!(::coconsole_poc_runtime)
    } else {
        match crate_name(RUNTIME_PACKAGE).map_err(|err| Error::new(name.span(), err.to_string()))? {
            FoundCrate::Itself => quote!(crate),
            FoundCrate::Name(alias) => {
                let path = syn::parse_str::<syn::Ident>(&alias).map_err(|err| {
                    Error::new(
                        name.span(),
                        format!("unsupported runtime crate alias: {err}"),
                    )
                })?;
                quote!(::#path)
            }
        }
    };
    let args = &sig.inputs;
    let output = &sig.output;
    let asyncness = &sig.asyncness;
    let is_async = asyncness.is_some();
    let await_call = is_async.then(|| quote!(.await));
    let cfg = function
        .attrs
        .iter()
        .filter(|attr| attr.path().is_ident("cfg"));
    let display_name = name.to_string();
    Ok(quote! {
        #function

        #(#cfg)*
        #[doc(hidden)]
        #vis mod #name {
            // Preserve ordinary unqualified types imported by the declaration.
            // Relative paths that depend on the original module depth are a POC limit.
            #[allow(unused_imports)]
            use super::*;

            pub const DESCRIPTOR: #runtime::Descriptor = #runtime::Descriptor {
                name: #display_name,
                asynchronous: #is_async,
            };

            pub #asyncness fn invoke(#args) #output {
                super::#name(#(#names),*) #await_call
            }
        }
    })
}
