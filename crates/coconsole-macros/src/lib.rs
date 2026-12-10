//! Procedural macros used by the Coconsole declarative facade.

use proc_macro::TokenStream;
use quote::quote;
use syn::{Item, parse_macro_input};

mod command;
mod container;
mod derive_args;
mod descriptor;
mod hook;
mod inputs;
mod service;
mod signature;
mod support;
mod type_check;

/// Declare a command on a function, or a named reuse on a unit struct.
/// The original handler remains callable; register either generated companion
/// through the same `Commands::register` method. Unannotated parameters of a
/// synchronous handler resolve from the application's frozen registry
/// (`Application::services`) after CLI binding and before the handler runs.
#[proc_macro_attribute]
pub fn command(args: TokenStream, item: TokenStream) -> TokenStream {
    let item = parse_macro_input!(item as Item);
    let expanded = match item {
        Item::Fn(function) => command::expand(args.into(), function),
        Item::Struct(registration) => command::expand_registration(args.into(), registration),
        other => Err(support::unsupported(
            &other,
            "#[command] requires a handler function or a unit struct for named reuse",
        )),
    };
    expanded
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

/// Declare the application-wide flag group on the root registration function.
#[proc_macro_attribute]
pub fn console(args: TokenStream, item: TokenStream) -> TokenStream {
    let function = parse_macro_input!(item as syn::ItemFn);
    console::expand(args.into(), function)
        .unwrap_or_else(|error| error.into_compile_error())
        .into()
}

/// Declare a transient service constructor and its generated descriptor.
#[proc_macro_attribute]
pub fn service(args: TokenStream, item: TokenStream) -> TokenStream {
    let item = parse_macro_input!(item as Item);
    let expanded = match item {
        Item::Fn(function) => service::expand(args.into(), function, quote!(Transient), "service"),
        other => Err(support::unsupported(
            &other,
            "#[service] requires a constructor function",
        )),
    };
    expanded
        .unwrap_or_else(|error| error.into_compile_error())
        .into()
}

/// Declare a singleton service constructor and its generated descriptor.
#[proc_macro_attribute]
pub fn singleton(args: TokenStream, item: TokenStream) -> TokenStream {
    let item = parse_macro_input!(item as Item);
    let expanded = match item {
        Item::Fn(function) => {
            service::expand(args.into(), function, quote!(Singleton), "singleton")
        }
        other => Err(support::unsupported(
            &other,
            "#[singleton] requires a constructor function",
        )),
    };
    expanded
        .unwrap_or_else(|error| error.into_compile_error())
        .into()
}

/// Declare a before lifecycle hook on a function and emit its typed descriptor.
///
/// The function takes no parameters or owned dependency parameters only and
/// returns `Result<(), CommandError>`. Register the generated
/// `<name>::HOOK` companion through `Hooks::register` and supply the
/// composed set through `Application::hooks`: before hooks then run in
/// registration order before the handler, and a failure prevents handler
/// execution. The companion also carries a generated adapter that resolves
/// the parameters from the frozen service registry (identity by parameter
/// name, like command injection); no execution context is passed to hooks —
/// the dispatcher owns it.
#[proc_macro_attribute]
pub fn before(args: TokenStream, item: TokenStream) -> TokenStream {
    let item = parse_macro_input!(item as Item);
    hook::expand_item(args.into(), item, "before")
        .unwrap_or_else(|error| error.into_compile_error())
        .into()
}

/// Declare an after lifecycle hook on a function and emit its typed descriptor.
///
/// See [`before`] for the supported signature and registration contract.
#[proc_macro_attribute]
pub fn after(args: TokenStream, item: TokenStream) -> TokenStream {
    let item = parse_macro_input!(item as Item);
    hook::expand_item(args.into(), item, "after")
        .unwrap_or_else(|error| error.into_compile_error())
        .into()
}

/// Declare a finally lifecycle hook on a function and emit its typed descriptor.
///
/// See [`before`] for the supported signature and registration contract.
#[proc_macro_attribute]
pub fn finally(args: TokenStream, item: TokenStream) -> TokenStream {
    let item = parse_macro_input!(item as Item);
    hook::expand_item(args.into(), item, "finally")
        .unwrap_or_else(|error| error.into_compile_error())
        .into()
}

/// Container attribute for service modules.
/// Generates `register_all(&mut Services)` from the tagged items inside.
#[proc_macro_attribute]
pub fn services(args: TokenStream, item: TokenStream) -> TokenStream {
    container::services(args, item)
}

/// Container attribute for command modules.
#[proc_macro_attribute]
pub fn commands(args: TokenStream, item: TokenStream) -> TokenStream {
    container::commands(args, item)
}

/// Container attribute for hook modules.
#[proc_macro_attribute]
pub fn hooks(args: TokenStream, item: TokenStream) -> TokenStream {
    container::hooks(args, item)
}

/// Composition entry macro generating
/// `pub mod app` with build/run entry points from one declaration.
#[proc_macro]
pub fn app(input: TokenStream) -> TokenStream {
    container::app(input)
}

/// Compose a frozen service registry
/// from whole modules (each exposing generated `register_all`).
#[proc_macro]
pub fn compose_services(input: TokenStream) -> TokenStream {
    container::compose_services(input)
}

/// Compose a validated hook set from
/// whole modules (each exposing generated `register_all`).
#[proc_macro]
pub fn compose_hooks(input: TokenStream) -> TokenStream {
    container::compose_hooks(input)
}

mod console;
