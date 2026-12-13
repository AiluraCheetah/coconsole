//! Procedural macros used by the Coconsole declarative facade.

use proc_macro::TokenStream;
use quote::quote;
use syn::{Item, parse_macro_input};

mod cli;
mod command;
mod companion;
mod composition;
mod dependency;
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
/// same expansion is emitted in every feature combination. A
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
/// declares no field attributes. The derive also generates the
/// internal preservation implementation a handler return requires,
/// so a derived type is directly returnable from a handler with
/// no hand-written glue; a hand-written preservation
/// implementation beside this derive duplicates the generated one
/// and fails to compile.
///
/// The implementation references the facade trait by its resolved
/// `coconsole` path, so Cargo renames of the facade keep working.
#[proc_macro_derive(CommandOutput, attributes(coconsole))]
pub fn command_output(item: TokenStream) -> TokenStream {
    let item = parse_macro_input!(item as syn::DeriveInput);
    output_derive::expand(item)
        .unwrap_or_else(|error| error.into_compile_error())
        .into()
}

/// Declares a command on a function, or a named reuse on a unit struct.
/// The original handler remains callable; register either generated companion
/// through the same `Commands::register` method. Unannotated parameters
/// resolve from the application's frozen registry (`Application::services`)
/// after CLI binding and before the handler runs; async handlers use the
/// async resolvers when polled.
///
/// To register from a parent module, keep the handler in its own module,
/// re-export the descriptor there (`pub use self::<handler>::COMMAND;`),
/// and register the re-export from the parent. The generated companion
/// follows the handler's visibility, so flag and output types keep their
/// natural visibility; no widening (such as `pub(crate)`) is required.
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
///
/// The `#[arg]`, `#[flag]`, and `#[args]` attributes are auxiliary
/// attributes of this derive, not standalone macros.
#[proc_macro_derive(Args, attributes(arg, flag, args))]
pub fn args(item: TokenStream) -> TokenStream {
    let item = parse_macro_input!(item as syn::DeriveInput);
    derive_args::expand(item)
        .unwrap_or_else(|error| error.into_compile_error())
        .into()
}

/// Declares the application-wide flag group on the root registration function.
///
/// Renamed from `#[console]`: the facade type keeps the name
/// `Console`, while the composition attribute is `#[cli]`.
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
    expand_service(args, item, quote!(Transient), "service")
}

/// Declares a singleton service constructor and its generated descriptor.
#[proc_macro_attribute]
pub fn singleton(args: TokenStream, item: TokenStream) -> TokenStream {
    expand_service(args, item, quote!(Singleton), "singleton")
}

/// Shared body of [`service`]/[`singleton`]: the two attributes differ
/// only in the lifetime token and the diagnostic label.
fn expand_service(
    args: TokenStream,
    item: TokenStream,
    lifetime: proc_macro2::TokenStream,
    label: &'static str,
) -> TokenStream {
    let item = parse_macro_input!(item as Item);
    let expanded = match item {
        Item::Fn(function) => service::expand(args.into(), function, lifetime, label),
        other => Err(support::unsupported(
            &other,
            &format!("#[{label}] requires a constructor function"),
        )),
    };
    expanded
        .unwrap_or_else(|error| error.into_compile_error())
        .into()
}

/// Declares a before lifecycle hook on a function and emits its typed descriptor.
///
/// The function takes no parameters or owned dependency parameters only
/// (at most one `#[cancellation]` token parameter) and returns
/// `Result<(), CommandError>`; an absent/`()` return is accepted as
/// infallible. The generated `<name>::HOOK` companion registers through
/// `Hooks::register`: before hooks then run in registration order before
/// the handler, and a failure prevents handler execution. No execution
/// context is passed to hooks — the dispatcher owns it.
#[proc_macro_attribute]
pub fn before(args: TokenStream, item: TokenStream) -> TokenStream {
    expand_hook(args, item, "before")
}

/// Declares an after lifecycle hook on a function and emits its typed descriptor.
///
/// See [`before`] for the supported signature and registration contract.
#[proc_macro_attribute]
pub fn after(args: TokenStream, item: TokenStream) -> TokenStream {
    expand_hook(args, item, "after")
}

/// Declares a finally lifecycle hook on a function and emits its typed descriptor.
///
/// See [`before`] for the supported signature and registration contract.
#[proc_macro_attribute]
pub fn finally(args: TokenStream, item: TokenStream) -> TokenStream {
    expand_hook(args, item, "finally")
}

/// Shared body of the lifecycle-hook attributes; they differ only in
/// the registration kind passed to `hook::expand_item`.
fn expand_hook(args: TokenStream, item: TokenStream, kind: &'static str) -> TokenStream {
    let item = parse_macro_input!(item as Item);
    hook::expand_item(args.into(), item, kind)
        .unwrap_or_else(|error| error.into_compile_error())
        .into()
}

/// Generates `register_all(&mut Services)` from the tagged items inside a
/// service module.
#[proc_macro_attribute]
pub fn services(args: TokenStream, item: TokenStream) -> TokenStream {
    composition::services(args, item)
}

/// Generates `register_all(&mut Commands)` from the tagged items inside a
/// command module.
#[proc_macro_attribute]
pub fn commands(args: TokenStream, item: TokenStream) -> TokenStream {
    composition::commands(args, item)
}

/// Generates `register_all(&mut Hooks)` from the tagged items inside a hook
/// module.
#[proc_macro_attribute]
pub fn hooks(args: TokenStream, item: TokenStream) -> TokenStream {
    composition::hooks(args, item)
}

/// Generates `pub mod app` with build/run entry points from one declaration.
#[proc_macro]
pub fn app(input: TokenStream) -> TokenStream {
    composition::app(input)
}

/// Composes a frozen service registry from whole modules (each exposing
/// generated `register_all`).
#[proc_macro]
pub fn compose_services(input: TokenStream) -> TokenStream {
    composition::compose_services(input)
}

/// Composes a validated hook set from whole modules (each exposing generated
/// `register_all`).
#[proc_macro]
pub fn compose_hooks(input: TokenStream) -> TokenStream {
    composition::compose_hooks(input)
}
