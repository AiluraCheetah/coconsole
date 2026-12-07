//! Wire the analyzed signature and typed descriptor behind the public attribute.

use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::{Attribute, Error, ItemFn, LitStr, Meta, Path, Result};

use crate::{descriptor, inputs, signature, support};

pub(crate) fn expand(args: TokenStream, mut function: ItemFn) -> Result<TokenStream> {
    let options = support::parse_options(args).map_err(|error| {
        Error::new(
            error.span(),
            "malformed command options; use bare #[command]",
        )
    })?;
    if let Some(option) = options.first() {
        return Err(support::unsupported(
            option,
            "command attribute options are not supported yet",
        ));
    }

    let sig = &function.sig;
    let name = &sig.ident;
    let vis = &function.vis;
    let analysis = signature::analyze(sig)?;
    let public_inputs = inputs::collect(&analysis.parameters)?;

    // Only the already-defined common Rust naming form is supported here;
    // custom names and aliases are owned by stage 03.09.
    let raw = name.to_string();
    let declared = raw.strip_prefix("r#").unwrap_or(&raw);
    let parts = declared.split('_');
    if !parts.clone().all(|part| {
        !part.is_empty()
            && part
                .bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
    }) {
        return Err(support::unsupported(
            name,
            "for now, use a lowercase snake_case command name without empty segments",
        ));
    }
    let effective = LitStr::new(&parts.collect::<Vec<_>>().join("-"), name.span());
    let declared = LitStr::new(declared, name.span());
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
    let metadata_type = syn::parse_quote!(#facade::__internal::CommandMetadata<'static>);
    let metadata_inputs = inputs::metadata(&public_inputs, &facade);
    let checks = inputs::check_group_scope(&public_inputs, &facade);
    let adapter = inputs::sync_adapter(&public_inputs, &analysis, &facade, name);
    let install_adapter = if adapter.is_empty() {
        quote!(::core::option::Option::None)
    } else {
        quote!(::core::option::Option::Some(Declaration::__invoke_sync))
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
        CommandMetadata::new(
            CommandIdentity::new(CommandName::new(#declared), CommandName::new(#effective), &[]),
            SchemaVersion::new(1),
            INPUTS,
        )
    });

    // Keeping the inherent impl beside the handler preserves relative type
    // paths. The companion need not name the async function's opaque future.
    let method = format_ident!("__typed", span = name.span());
    let typed = descriptor::emit(
        descriptor::Site {
            name: &method,
            visibility: &syn::parse_quote!(pub),
            receiver: true,
        },
        name,
        &analysis,
        &facade,
        &metadata_type,
        &metadata,
    );
    let gates = conditional_attrs(&function.attrs)?;
    let name = name.clone();
    let vis = vis.clone();
    inputs::strip_markers(&mut function);

    Ok(quote! {
        #function

        #(#gates)*
        #vis mod #name {
            /// The typed declaration produced by the command attribute.
            pub const COMMAND: #facade::__internal::CommandDescriptor<Declaration> =
                #facade::__internal::generated_command(
                    Declaration { _private: () },
                    |declaration| *declaration.__typed().declaration().meta(),
                    #install_adapter,
                );

            #[doc(hidden)]
            pub struct Declaration {
                _private: (),
            }
        }

        #(#gates)*
        impl #name::Declaration {
            #[doc(hidden)]
            #typed
            #binder
            #adapter
        }
    })
}

fn activates_command(path: &Path, facade: &Path) -> bool {
    if path.is_ident("command") {
        return true;
    }
    let mut segments = path.segments.iter();
    let Some((namespace, command)) = segments.next().zip(segments.next()) else {
        return false;
    };
    segments.next().is_none()
        && facade
            .segments
            .last()
            .is_some_and(|alias| alias.ident == namespace.ident)
        && command.ident == "command"
}

fn conditional_attrs(attrs: &[Attribute]) -> Result<Vec<TokenStream>> {
    attrs
        .iter()
        .filter_map(|attr| conditional_meta(&attr.meta).transpose())
        .map(|meta| meta.map(|meta| quote!(#[#meta])))
        .collect()
}

fn conditional_meta(meta: &Meta) -> Result<Option<TokenStream>> {
    if meta.path().is_ident("cfg") {
        return Ok(Some(quote!(#meta)));
    }
    let Meta::List(list) = meta else {
        return Ok(None);
    };
    if !list.path.is_ident("cfg_attr") {
        return Ok(None);
    }
    let items = support::parse_options(list.tokens.clone())?;
    let mut items = items.iter();
    let Some(condition) = items.next() else {
        return Ok(None);
    };
    let nested: Vec<_> = items
        .filter_map(|item| conditional_meta(item).transpose())
        .collect::<Result<_>>()?;
    Ok((!nested.is_empty()).then(|| quote!(cfg_attr(#condition, #(#nested),*))))
}
