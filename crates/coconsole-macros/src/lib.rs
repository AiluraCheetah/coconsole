//! Procedural macros used by the Coconsole declarative facade.

use proc_macro::TokenStream;
use syn::{ItemFn, parse_macro_input};

mod command;
mod derive_args;
mod descriptor;
mod inputs;
mod signature;
mod support;

/// Expose a command declaration without replacing the annotated function.
#[proc_macro_attribute]
pub fn command(args: TokenStream, item: TokenStream) -> TokenStream {
    let function = parse_macro_input!(item as ItemFn);
    command::expand(args.into(), function)
        .unwrap_or_else(|error| error.into_compile_error())
        .into()
}

/// Describe explicitly annotated positional and named fields as a command group.
#[proc_macro_derive(Args, attributes(arg, flag, args))]
pub fn args(item: TokenStream) -> TokenStream {
    let item = parse_macro_input!(item as syn::DeriveInput);
    derive_args::expand(item)
        .unwrap_or_else(|error| error.into_compile_error())
        .into()
}
