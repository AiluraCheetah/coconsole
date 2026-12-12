//! The `app!` entry macro: grammar parsing and the generated
//! `pub mod <name>` with build/run entry points.

use proc_macro::TokenStream;
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::parse::{Parse, ParseStream};
use syn::{Ident, LitStr, Path, Token};

use crate::support;

/// Parses a comma-separated path list inside `[...]` (the `app!` grammar).
fn parse_path_list(input: ParseStream) -> syn::Result<Vec<Path>> {
    let content;
    syn::bracketed!(content in input);
    super::parse_comma_paths(&content)
}

/// Parsed `app!` grammar: required `name:`/`hooks:`, optional `as:` rename, `sync_hooks: derived`, `flavor: multi_thread`.
struct AppArgs {
    name: LitStr,
    services: Vec<Path>,
    commands: Vec<Path>,
    hooks: Vec<Path>,
    module: Ident,
    sync_hooks: bool,
    flavor_multi_thread: bool,
}

impl Parse for AppArgs {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let mut name: Option<LitStr> = None;
        let mut services: Vec<Path> = Vec::new();
        let mut commands: Vec<Path> = Vec::new();
        let mut hooks: Option<Vec<Path>> = None;
        let mut module: Option<Ident> = None;
        let mut sync_hooks = false;
        let mut flavor_multi_thread = false;
        while !input.is_empty() {
            if input.peek(Token![as]) {
                input.parse::<Token![as]>()?;
                input.parse::<Token![:]>()?;
                module = Some(input.parse()?);
                if input.peek(Token![,]) {
                    input.parse::<Token![,]>()?;
                }
                continue;
            }
            let field: Ident = input.parse()?;
            input.parse::<Token![:]>()?;
            match field.to_string().as_str() {
                "name" => name = Some(input.parse()?),
                "services" => {
                    services = parse_path_list(input)?;
                }
                "commands" => {
                    commands = parse_path_list(input)?;
                }
                "hooks" => {
                    hooks = Some(parse_path_list(input)?);
                }
                "sync_hooks" => {
                    let value: Ident = input.parse()?;
                    if value != "derived" {
                        return Err(syn::Error::new(
                            value.span(),
                            "sync_hooks only supports `derived`",
                        ));
                    }
                    sync_hooks = true;
                }
                "flavor" => {
                    let value: Ident = input.parse()?;
                    if value != "multi_thread" {
                        return Err(syn::Error::new(
                            value.span(),
                            "flavor only supports `multi_thread`",
                        ));
                    }
                    flavor_multi_thread = true;
                }
                other => {
                    return Err(syn::Error::new(
                        field.span(),
                        format!("unknown console field `{other}`"),
                    ));
                }
            }
            if input.peek(Token![,]) {
                input.parse::<Token![,]>()?;
            }
        }
        Ok(Self {
            name: name.ok_or_else(|| {
                syn::Error::new(proc_macro2::Span::call_site(), "console! requires `name:`")
            })?,
            services,
            commands,
            hooks: hooks.ok_or_else(|| {
                syn::Error::new(proc_macro2::Span::call_site(), "console! requires `hooks:`")
            })?,
            module: module
                .unwrap_or_else(|| syn::Ident::new("app", proc_macro2::Span::call_site())),
            sync_hooks,
            flavor_multi_thread,
        })
    }
}

pub fn app(input: TokenStream) -> TokenStream {
    super::finish(expand_app(input))
}

/// Expands `app!` into the generated `pub mod <name>` with build/run entry points.
fn expand_app(input: TokenStream) -> syn::Result<TokenStream2> {
    let args: AppArgs = syn::parse(input)?;
    let AppArgs {
        name,
        services,
        commands,
        hooks,
        module,
        sync_hooks,
        flavor_multi_thread,
    } = args;
    let facade = support::facade_path(proc_macro2::Span::call_site())?;
    let flavor_line = if flavor_multi_thread {
        quote!(app.tokio_multithread();)
    } else {
        TokenStream2::new()
    };
    let build_sync_fn = if sync_hooks {
        quote! {
            pub fn build_sync(
            ) -> Result<#facade::CommandApplication, #facade::CompositionError> {
                build_inner(#facade::compose_hooks![#(#hooks),*]?.sync_only())
            }
        }
    } else {
        TokenStream2::new()
    };
    let run_sync_body = if sync_hooks {
        quote!(build_sync())
    } else {
        quote!(build())
    };
    // One `run_*` entrypoint shape; only the builder call and the
    // application method differ.
    let run_entrypoint = |fn_name: &str, builder: &TokenStream2, method: &str| -> TokenStream2 {
        let fn_ident = syn::Ident::new(fn_name, proc_macro2::Span::call_site());
        let method_ident = syn::Ident::new(method, proc_macro2::Span::call_site());
        quote! {
            pub fn #fn_ident() -> ::std::process::ExitCode {
                match #builder {
                    Ok(app) => app.#method_ident(),
                    Err(error) => error.render_and_exit(),
                }
            }
        }
    };
    // The Tokio entrypoint exists only with the multithread flavor:
    // `CommandApplication::run_tokio` is feature-gated upstream, so
    // emitting it unconditionally breaks synchronous-only builds.
    let run_tokio_fn = if flavor_multi_thread {
        run_entrypoint("run_tokio", &quote!(build()), "run_tokio")
    } else {
        TokenStream2::new()
    };
    let run_sync_fn = run_entrypoint("run_sync", &run_sync_body, "run");
    Ok(quote! {
        pub mod #module {
            use #facade::{
                Application, CommandApplication, Commands, CompositionError, HookSet,
            };

            fn build_inner(
                hook_set: HookSet,
            ) -> Result<CommandApplication, CompositionError> {
                Ok(Application::new(#name)
                    .version(env!("CARGO_PKG_VERSION"))
                    .services(#facade::compose_services![#(#services),*]?)
                    .hooks(hook_set)
                    .commands(Commands::compose(|commands| {
                        #(#commands::register_all(commands);)*
                    })?)?)
            }

            pub fn build() -> Result<CommandApplication, CompositionError> {
                let mut app = build_inner(#facade::compose_hooks![#(#hooks),*]?)?;
                #flavor_line
                Ok(app)
            }

            #build_sync_fn

            #run_tokio_fn

            #run_sync_fn
        }
    })
}

#[cfg(test)]
mod tests {
    use super::AppArgs;

    fn parse(source: &str) -> Result<AppArgs, syn::Error> {
        syn::parse_str(source)
    }

    fn parse_err(source: &str) -> String {
        match parse(source) {
            Ok(_) => panic!("expected a parse error for {source:?}"),
            Err(error) => error.to_string(),
        }
    }

    #[test]
    fn minimal_grammar_defaults() {
        let args = parse(r#"name: "tool", hooks: []"#).unwrap();
        assert_eq!(args.module, "app");
        assert!(!args.sync_hooks);
        assert!(!args.flavor_multi_thread);
        assert!(args.services.is_empty() && args.commands.is_empty());
    }

    #[test]
    fn rename_sync_hooks_and_flavor() {
        let args = parse(
            r#"name: "tool", hooks: [], as: console, sync_hooks: derived, flavor: multi_thread"#,
        )
        .unwrap();
        assert_eq!(args.module, "console");
        assert!(args.sync_hooks);
        assert!(args.flavor_multi_thread);
    }

    #[test]
    fn missing_required_fields() {
        let err = parse_err("hooks: []");
        assert!(err.contains("console! requires `name:`"), "{err}");
        let err = parse_err(r#"name: "tool""#);
        assert!(err.contains("console! requires `hooks:`"), "{err}");
    }

    #[test]
    fn unknown_and_unsupported_values() {
        for (source, expected) in [
            (
                r#"name: "tool", hooks: [], bogus: 1"#,
                "unknown console field `bogus`",
            ),
            (
                r#"name: "tool", hooks: [], sync_hooks: foo"#,
                "sync_hooks only supports `derived`",
            ),
            (
                r#"name: "tool", hooks: [], flavor: current_thread"#,
                "flavor only supports `multi_thread`",
            ),
        ] {
            let err = parse_err(source);
            assert!(err.contains(expected), "{err}");
        }
    }
}
