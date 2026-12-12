//! Wires the analyzed signature and typed descriptor behind the public attribute.

use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::{ItemFn, LitStr, Result};

use crate::{companion, descriptor, inputs, signature, support};

mod activation;
mod options;
mod registration;

pub(crate) use registration::expand_registration;

use activation::{activates_command, activates_hook};
use options::Naming;

/// Expands `#[command]` on a handler into the preserved fn plus its typed companion descriptor and sync/async adapters.
pub(crate) fn expand(args: TokenStream, mut function: ItemFn) -> Result<TokenStream> {
    let options = Naming::parse(args)?;

    let sig = &function.sig;
    let name = &sig.ident;
    let vis = &function.vis;
    let analysis = signature::analyze(sig)?;
    let public_inputs = inputs::collect(&analysis.parameters)?;

    // The authored Rust identity is preserved even when the CLI spelling is explicit.
    let raw = name.to_string();
    let declared = raw.strip_prefix("r#").unwrap_or(&raw);
    let parts = declared.split('_');
    if options.name.is_none()
        && !parts.clone().all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        })
    {
        return Err(support::unsupported(
            name,
            "for now, use a lowercase snake_case command name without empty segments",
        ));
    }
    let effective = LitStr::new(&parts.collect::<Vec<_>>().join("-"), name.span());
    let declared = LitStr::new(declared, name.span());
    let annotation = match options.name {
        Some(name) => quote!(::core::option::Option::Some(CommandName::new(#name))),
        None => quote!(::core::option::Option::None),
    };
    let aliases = options.aliases.unwrap_or_default();
    let facade = support::facade_path(name.span())?;
    if let Some(attribute) = function
        .attrs
        .iter()
        .find(|attr| activates_command(attr.path(), &facade))
    {
        return Err(support::unsupported(
            attribute,
            "duplicate #[command] activation; keep only one command attribute",
        ));
    }
    if let Some(attribute) = function
        .attrs
        .iter()
        .find(|attr| activates_hook(attr.path(), &facade))
    {
        return Err(support::unsupported(
            attribute,
            "a command handler may have only one #[command], #[before], #[after], or #[finally] activation",
        ));
    }
    let machine_disabled = options.machine_disabled;
    let metadata_type = syn::parse_quote!(#facade::__internal::CommandMetadata<'static>);
    let metadata_inputs = inputs::metadata(&public_inputs, &facade);
    let checks = inputs::check_group_scope(&public_inputs, &facade);
    let adapter = inputs::sync_adapter(&public_inputs, &analysis, &facade, name)?;
    let install_adapter = if adapter.is_empty() {
        quote!(::core::option::Option::None)
    } else {
        quote!(::core::option::Option::Some(Declaration::__invoke_sync))
    };
    let async_adapter = inputs::async_adapter(&public_inputs, &analysis, &facade, name)?;
    let install_async_adapter = if async_adapter.is_empty() {
        quote!(::core::option::Option::None)
    } else {
        quote!(::core::option::Option::Some(Declaration::__invoke_async))
    };
    let binder = if inputs::has_group(&public_inputs) {
        inputs::group_binder(&public_inputs, &facade)
    } else {
        let positionals = inputs::positional_binder(&public_inputs, &facade);
        let flags = inputs::flag_binder(&public_inputs, &facade);
        quote!(#positionals #flags)
    };
    let metadata = syn::parse_quote!({
        use #facade::__internal::{CommandIdentity, CommandMetadata, CommandName, SchemaVersion};
        const INPUTS: &[#facade::__internal::PublicInput<'static>] = #metadata_inputs;
        #checks
        const ALIASES: &[CommandName<'static>] = &[#(CommandName::new(#aliases)),*];
        CommandMetadata::new(
            CommandIdentity::new(CommandName::new(#declared), CommandName::new(#effective), &[]),
            SchemaVersion::new(1),
            INPUTS,
        ).with_machine_disabled(#machine_disabled)
        .resolve_names(#annotation, ::core::option::Option::None, ::core::option::Option::Some(ALIASES))
    });

    // Keeping the inherent impl beside the handler preserves relative type
    // paths. The companion need not name the async function's opaque future.
    let method = format_ident!("__typed", span = name.span());
    let output = match &analysis.output {
        signature::Return::ImplicitUnit => quote!(()),
        signature::Return::Declared(ty) => quote!(#ty),
    };
    let typed = descriptor::emit(
        descriptor::Site {
            name: &method,
            visibility: &syn::parse_quote!(pub),
            receiver: true,
        },
        &facade,
        &descriptor::DescriptorSpec {
            kind: descriptor::DescriptorKind::Command,
            metadata_type: &metadata_type,
            metadata: &metadata,
            param_types: analysis
                .parameters
                .iter()
                .map(|parameter| parameter.ty)
                .collect(),
            output,
            invoker_arg: quote!(#name),
        },
        analysis.mode == signature::Mode::Async,
    );
    let gates = support::conditional_attrs(&function.attrs)?;
    let name = name.clone();
    let vis = vis.clone();
    inputs::strip_markers(&mut function);

    let head = quote! {
        /// The typed declaration produced by the command attribute.
        pub const COMMAND: #facade::__internal::CommandDescriptor<Declaration> =
            #facade::__internal::generated_command(
                Declaration { _private: () },
                |declaration| *declaration.__typed().declaration().meta(),
                #install_adapter,
                #install_async_adapter,
            );
    };
    let body = quote! {
        #[doc(hidden)]
        #typed
        #binder
        #adapter
        #async_adapter
    };
    let companion = companion::emit(&vis, &name, &gates, head, body);

    Ok(quote! {
        #function

        #companion
    })
}
