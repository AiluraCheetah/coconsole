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
mod output_derive;
mod service;
mod signature;
mod support;
mod type_check;

/// Generates a `CommandOutput` implementation for a custom output type.
///
/// The derive is unconditional: no cargo feature gates it, and the
/// same expansion is emitted in every feature combination (D54). A
/// bare derive is text-only: `render_text` delegates to the type's
/// `std::fmt::Display` implementation, the `JSON_CAPABLE` constant is
/// `false`, and no serializer enters the dependency graph. Opt into
/// JSON capability with the `#[coconsole(json)]` helper attribute
/// (bare `json`, `json = true`, or the explicit text-only
/// `json = false`): the generated `render_json` then delegates to
/// the facade's internal serializer, which exists only under the
/// facade `json` feature, so a JSON-opted type compiled without that
/// feature fails loudly instead of silently degrading to text. The
/// type must also implement `serde::Serialize` (typically via a
/// serde derive beside this one); which fields serialize, and how
/// they are named or skipped, stay serde's grammar -- this derive
/// declares no field attributes.
///
/// The implementation references the facade trait by its resolved
/// `coconsole` path, so Cargo renames of the facade keep working.
/// Decision provenance: the maintainer confirmed this contract via
/// the stage coordinator on 2026-12-11 (see SPEC-17). Compiled
/// examples live in the downstream fixtures, which cover the derive
/// with and without JSON capability plus malformed use.
#[proc_macro_derive(CommandOutput, attributes(coconsole))]
pub fn command_output(item: TokenStream) -> TokenStream {
    let item = parse_macro_input!(item as syn::DeriveInput);
    output_derive::expand(item)
        .unwrap_or_else(|error| error.into_compile_error())
        .into()
}

/// Declares a command on a function, or a named reuse on a unit struct.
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

/// Describes explicitly annotated positional and named fields as a command group.
#[proc_macro_derive(Args, attributes(arg, flag, args))]
pub fn args(item: TokenStream) -> TokenStream {
    let item = parse_macro_input!(item as syn::DeriveInput);
    derive_args::expand(item)
        .unwrap_or_else(|error| error.into_compile_error())
        .into()
}

/// Declares the application-wide flag group on the root registration function.
///
/// Renamed from `#[console]` (D9/D52): the facade type keeps the name
/// `Console` (SPEC-16), while the composition attribute is `#[cli]`.
#[proc_macro_attribute]
pub fn cli(args: TokenStream, item: TokenStream) -> TokenStream {
    let function = parse_macro_input!(item as syn::ItemFn);
    cli::expand(args.into(), function)
        .unwrap_or_else(|error| error.into_compile_error())
        .into()
}

/// Former name of [`cli`], retained only to emit a migration diagnostic.
///
/// ```compile_fail
/// use coconsole_macros::console;
///
/// #[console(globals = FlagGroup)]
/// fn register(commands: &mut ()) {}
/// ```
#[proc_macro_attribute]
pub fn console(_args: TokenStream, _item: TokenStream) -> TokenStream {
    syn::Error::new(
        proc_macro2::Span::call_site(),
        "#[console] was renamed to #[cli]; replace #[console(globals = FlagGroup)] with #[cli(globals = FlagGroup)]",
    )
    .to_compile_error()
    .into()
}

/// Declares a transient service constructor and its generated descriptor.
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

/// Declares a singleton service constructor and its generated descriptor.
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

/// Declares a before lifecycle hook on a function and emits its typed descriptor.
///
/// The function takes no parameters or owned dependency parameters only and
/// returns `Result<(), CommandError>`. The generated `<name>::HOOK`
/// companion registers through `Hooks::register`, and the composed set is
/// supplied through `Application::hooks`: before hooks then run in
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

/// Declares an after lifecycle hook on a function and emits its typed descriptor.
///
/// See [`before`] for the supported signature and registration contract.
#[proc_macro_attribute]
pub fn after(args: TokenStream, item: TokenStream) -> TokenStream {
    let item = parse_macro_input!(item as Item);
    hook::expand_item(args.into(), item, "after")
        .unwrap_or_else(|error| error.into_compile_error())
        .into()
}

/// Declares a finally lifecycle hook on a function and emits its typed descriptor.
///
/// See [`before`] for the supported signature and registration contract.
#[proc_macro_attribute]
pub fn finally(args: TokenStream, item: TokenStream) -> TokenStream {
    let item = parse_macro_input!(item as Item);
    hook::expand_item(args.into(), item, "finally")
        .unwrap_or_else(|error| error.into_compile_error())
        .into()
}

/// Generates `register_all(&mut Services)` from the tagged items inside a
/// service module.
#[proc_macro_attribute]
pub fn services(args: TokenStream, item: TokenStream) -> TokenStream {
    container::services(args, item)
}

/// Generates `register_all(&mut Commands)` from the tagged items inside a
/// command module.
#[proc_macro_attribute]
pub fn commands(args: TokenStream, item: TokenStream) -> TokenStream {
    container::commands(args, item)
}

/// Generates `register_all(&mut Hooks)` from the tagged items inside a hook
/// module.
#[proc_macro_attribute]
pub fn hooks(args: TokenStream, item: TokenStream) -> TokenStream {
    container::hooks(args, item)
}

/// Generates `pub mod app` with build/run entry points from one declaration.
#[proc_macro]
pub fn app(input: TokenStream) -> TokenStream {
    container::app(input)
}

/// Composes a frozen service registry from whole modules (each exposing
/// generated `register_all`).
#[proc_macro]
pub fn compose_services(input: TokenStream) -> TokenStream {
    container::compose_services(input)
}

/// Composes a validated hook set from whole modules (each exposing generated
/// `register_all`).
#[proc_macro]
pub fn compose_hooks(input: TokenStream) -> TokenStream {
    container::compose_hooks(input)
}

mod cli;
