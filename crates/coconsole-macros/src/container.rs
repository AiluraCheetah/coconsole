//! Container attributes that generate a module's `register_all` from
//! the item attributes already declared inside it, plus the `app!`
//! composition entry macro.

use proc_macro::TokenStream;
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::parse::{Parse, ParseStream};
use syn::{Attribute, Ident, Item, ItemMod, LitStr, Path, Token};

use crate::support;

fn last_segment(attr: &Attribute) -> Option<String> {
    attr.path()
        .segments
        .last()
        .map(|segment| segment.ident.to_string())
}

fn collect(item: TokenStream2, wanted: &[&str]) -> syn::Result<(ItemMod, Vec<Ident>)> {
    let item_mod: ItemMod = syn::parse2(item)?;
    let Some((_, items)) = &item_mod.content else {
        return Err(syn::Error::new(
            item_mod.ident.span(),
            "container attribute requires an inline module body",
        ));
    };
    let mut names = Vec::new();
    for item in items {
        if let Item::Fn(function) = item
            && function
                .attrs
                .iter()
                .any(|attr| last_segment(attr).is_some_and(|s| wanted.contains(&s.as_str())))
        {
            names.push(function.sig.ident.clone());
        }
    }
    Ok((item_mod, names))
}

fn with_generated(item_mod: ItemMod, generated: Item) -> TokenStream2 {
    let ItemMod {
        attrs,
        vis,
        unsafety,
        mod_token,
        ident,
        content,
        semi,
    } = item_mod;
    let (_, mut items) = content.expect("checked by collect");
    items.push(generated);
    quote! {
        #(#attrs)*
        #vis #unsafety #mod_token #ident {
            #(#items)*
        }
        #semi
    }
}

/// Parses a comma-separated path list inside `[...]` (the `app!` grammar).
fn parse_path_list(input: ParseStream) -> syn::Result<Vec<Path>> {
    let content;
    syn::bracketed!(content in input);
    parse_comma_paths(&content)
}

/// Parses a comma-separated path list (the `compose_*` grammar).
fn parse_module_list(input: ParseStream) -> syn::Result<Vec<Path>> {
    parse_comma_paths(input)
}

fn parse_comma_paths(input: ParseStream) -> syn::Result<Vec<Path>> {
    let mut paths = Vec::new();
    while !input.is_empty() {
        paths.push(input.parse::<Path>()?);
        if input.peek(Token![,]) {
            input.parse::<Token![,]>()?;
        } else {
            break;
        }
    }
    Ok(paths)
}

pub fn services(args: TokenStream, item: TokenStream) -> TokenStream {
    expand_container(
        args,
        item,
        &["service", "singleton"],
        ContainerKind::Services,
    )
}

pub fn commands(args: TokenStream, item: TokenStream) -> TokenStream {
    expand_container(args, item, &["command"], ContainerKind::Commands)
}

pub fn hooks(args: TokenStream, item: TokenStream) -> TokenStream {
    expand_container(
        args,
        item,
        &["before", "after", "finally"],
        ContainerKind::Hooks,
    )
}

#[derive(Clone, Copy)]
enum ContainerKind {
    Services,
    Commands,
    Hooks,
}

fn expand_container(
    args: TokenStream,
    item: TokenStream,
    wanted: &[&str],
    kind: ContainerKind,
) -> TokenStream {
    let expanded = expand_container_inner(args, item, wanted, kind);
    expanded
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

fn expand_container_inner(
    args: TokenStream,
    item: TokenStream,
    wanted: &[&str],
    kind: ContainerKind,
) -> syn::Result<TokenStream2> {
    if !args.is_empty() {
        return Err(syn::Error::new(
            proc_macro2::Span::call_site(),
            "container attributes take no arguments",
        ));
    }
    let (item_mod, names) = collect(item.into(), wanted)?;
    let facade = support::facade_path(item_mod.ident.span())?;
    // (parameter, registry type, return type, companion const, `?` tail)
    let (param, registry_ty, return_ty, companion, question) = match kind {
        ContainerKind::Services => (
            syn::Ident::new("services", proc_macro2::Span::call_site()),
            quote!(#facade::Services),
            quote!(-> Result<(), #facade::ServiceRegistrationError>),
            syn::Ident::new("SERVICE", proc_macro2::Span::call_site()),
            quote!(?),
        ),
        ContainerKind::Commands => (
            syn::Ident::new("commands", proc_macro2::Span::call_site()),
            quote!(#facade::Commands),
            TokenStream2::new(),
            syn::Ident::new("COMMAND", proc_macro2::Span::call_site()),
            TokenStream2::new(),
        ),
        ContainerKind::Hooks => (
            syn::Ident::new("hooks", proc_macro2::Span::call_site()),
            quote!(#facade::Hooks),
            TokenStream2::new(),
            syn::Ident::new("HOOK", proc_macro2::Span::call_site()),
            TokenStream2::new(),
        ),
    };
    let tail = if matches!(kind, ContainerKind::Services) {
        quote!(Ok(()))
    } else {
        TokenStream2::new()
    };
    let generated: Item = syn::parse_quote! {
        pub fn register_all(#param: &mut #registry_ty) #return_ty {
            #(#param.register(#names::#companion)#question;)*
            #tail
        }
    };
    Ok(with_generated(item_mod, generated))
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

/// Composes a frozen service registry from the listed modules, registering
/// each module's generated `register_all`. The proc-macro form avoids
/// `macro_rules` path-fragment follow restrictions around `::register_all`.
pub fn compose_services(input: TokenStream) -> TokenStream {
    compose(input, true)
}

/// Composes a validated `HookSet` from the listed modules, mapping
/// composition errors into `CompositionError`.
pub fn compose_hooks(input: TokenStream) -> TokenStream {
    compose(input, false)
}

/// Shared body of [`compose_services`]/[`compose_hooks`].
fn compose(input: TokenStream, services: bool) -> TokenStream {
    let expanded = (|| -> syn::Result<TokenStream2> {
        let parsed: Vec<Path> = syn::parse::Parser::parse2(
            |input: ParseStream| parse_module_list(input),
            TokenStream2::from(input),
        )?;
        let facade = support::facade_path(proc_macro2::Span::call_site())?;
        Ok(if services {
            quote! {
                #facade::Services::compose(|services| {
                    #(#parsed::register_all(services)?;)*
                    Ok(())
                })
            }
        } else {
            quote! {
                #facade::Hooks::compose(|hooks| {
                    #(#parsed::register_all(hooks);)*
                })
                .map_err(#facade::CompositionError::from)
            }
        })
    })();
    expanded
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

pub fn app(input: TokenStream) -> TokenStream {
    let expanded = expand_app(input);
    expanded
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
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
    let run_tokio_fn = run_entrypoint("run_tokio", &quote!(build()), "run_tokio");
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
