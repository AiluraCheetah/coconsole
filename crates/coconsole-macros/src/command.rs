//! Wires the analyzed signature and typed descriptor behind the public attribute.

use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::{Error, Expr, ItemFn, ItemStruct, Lit, LitStr, Meta, Path, Result};

use crate::{descriptor, inputs, signature, support};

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
    let gates = support::conditional_attrs(&function.attrs)?;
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
                    #install_async_adapter,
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
            #async_adapter
        }
    })
}

/// Generates a composition-site declaration pointing to an existing generated
/// descriptor.
pub(crate) fn expand_registration(args: TokenStream, item: ItemStruct) -> Result<TokenStream> {
    if !matches!(item.fields, syn::Fields::Unit)
        || !item.generics.params.is_empty()
        || item.generics.where_clause.is_some()
    {
        return Err(support::unsupported(
            &item,
            "named command reuse requires a nongeneric unit struct",
        ));
    }
    let mut reuse = None;
    let mut name = None;
    let mut machine_disabled = None;
    for option in support::parse_options(args)? {
        let Meta::NameValue(option) = option else {
            return Err(support::unsupported(
                &option,
                "expected reuse or name assignment",
            ));
        };
        if option.path.is_ident("reuse") && reuse.is_none() {
            let Expr::Path(path) = option.value else {
                return Err(support::unsupported(
                    &option.value,
                    "reuse must be a command path",
                ));
            };
            if path.qself.is_some()
                || path
                    .path
                    .segments
                    .iter()
                    .any(|segment| !segment.arguments.is_empty())
            {
                return Err(support::unsupported(&path, "reuse must be a command path"));
            }
            reuse = Some(path.path);
        } else if option.path.is_ident("name") && name.is_none() {
            name = Some(string_literal(
                &option.value,
                "command name must be a string literal",
            )?);
        } else if option.path.is_ident("machine") && machine_disabled.is_none() {
            // The reuse form accepts the same option and
            // applies it to this registration only.
            machine_disabled = Some(parse_machine_disabled(&option.value)?);
        } else {
            return Err(support::unsupported(
                &option.path,
                "use exactly one reuse and one name option, plus an optional machine option",
            ));
        }
    }
    let Some((reuse, name)) = reuse.zip(name) else {
        return Err(support::unsupported(
            &item.ident,
            "named command reuse needs a handler path and a name",
        ));
    };
    let ident = &item.ident;
    let visibility = &item.vis;
    let facade = support::facade_path(ident.span())?;
    let gates = support::conditional_attrs(&item.attrs)?;
    // Absent option: the reused handler's own declaration is unchanged.
    let machine_override = match machine_disabled {
        Some(disabled) => quote!(::core::option::Option::Some(#disabled)),
        None => quote!(::core::option::Option::None),
    };
    Ok(quote! {
        #item
        #(#gates)*
        impl #ident {
            /// The generated registration of an existing command under a different name.
            #visibility const COMMAND: #facade::__internal::CommandDescriptor<#reuse::Declaration> =
                #facade::__internal::generated_registration(#reuse::COMMAND, #name, #machine_override);
        }
    })
}

#[derive(Default)]
struct Naming {
    name: Option<LitStr>,
    aliases: Option<Vec<LitStr>>,
    machine_disabled: bool,
    machine_seen: bool,
}

impl Naming {
    fn parse(args: TokenStream) -> Result<Self> {
        let options = support::parse_options(args).map_err(|error| {
            Error::new(
                error.span(),
                "malformed command options; use name = \"...\", aliases = [...], or machine = false",
            )
        })?;
        let mut naming = Self::default();
        for option in options {
            let Meta::NameValue(option) = option else {
                return Err(support::unsupported(
                    &option,
                    "expected a command name or aliases assignment",
                ));
            };
            if option.path.is_ident("name") {
                if naming.name.is_some() {
                    return Err(support::unsupported(
                        &option.path,
                        "duplicate command name option",
                    ));
                }
                naming.name = Some(string_literal(
                    &option.value,
                    "command name must be a string literal",
                )?);
            } else if option.path.is_ident("aliases") {
                if naming.aliases.is_some() {
                    return Err(support::unsupported(
                        &option.path,
                        "duplicate command aliases option",
                    ));
                }
                let Expr::Array(array) = option.value else {
                    return Err(support::unsupported(
                        &option.value,
                        "command aliases must be an array of string literals",
                    ));
                };
                naming.aliases = Some(
                    array
                        .elems
                        .iter()
                        .map(|expr| string_literal(expr, "command alias must be a string literal"))
                        .collect::<Result<_>>()?,
                );
            } else if option.path.is_ident("machine") {
                if naming.machine_seen {
                    return Err(support::unsupported(
                        &option.path,
                        "duplicate command machine option",
                    ));
                }
                naming.machine_seen = true;
                naming.machine_disabled = parse_machine_disabled(&option.value)?;
            } else {
                return Err(support::unsupported(
                    &option,
                    "unknown command option; use name, aliases, or machine",
                ));
            }
        }
        Ok(naming)
    }
}

/// Parses the `machine` command option: only the boolean literal
/// `false` is accepted. A command can refuse machine mode but
/// never force-enable it; `true`, a non-boolean value, and a duplicate
/// option are compile errors at the declaration.
fn parse_machine_disabled(value: &Expr) -> Result<bool> {
    if let Expr::Lit(literal) = value
        && let Lit::Bool(boolean) = &literal.lit
    {
        return if boolean.value {
            Err(support::unsupported(
                value,
                "command machine option only accepts false; a command can disable machine mode but cannot force-enable it",
            ))
        } else {
            Ok(true)
        };
    }
    Err(support::unsupported(
        value,
        "command machine option must be the boolean literal false",
    ))
}

fn string_literal(expr: &Expr, message: &str) -> Result<LitStr> {
    if let Expr::Lit(literal) = expr
        && let Lit::Str(value) = &literal.lit
    {
        Ok(value.clone())
    } else {
        Err(support::unsupported(expr, message))
    }
}

fn activates_hook(path: &Path, facade: &Path) -> bool {
    fn is_hook(ident: &syn::Ident) -> bool {
        ident == "before" || ident == "after" || ident == "finally"
    }
    if path.is_ident("before") || path.is_ident("after") || path.is_ident("finally") {
        return true;
    }
    let mut segments = path.segments.iter();
    let Some((namespace, hook)) = segments.next().zip(segments.next()) else {
        return false;
    };
    segments.next().is_none()
        && facade
            .segments
            .last()
            .is_some_and(|alias| alias.ident == namespace.ident)
        && is_hook(&hook.ident)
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
