//! `compose_services!`/`compose_hooks!`: build a frozen registry or
//! validated hook set from modules exposing a generated `register_all`.

use proc_macro::TokenStream;
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::Path;
use syn::parse::ParseStream;

use crate::support;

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
    super::finish(expanded)
}

/// Parses the bare comma-separated module path list.
fn parse_module_list(input: ParseStream) -> syn::Result<Vec<Path>> {
    super::parse_comma_paths(input)
}
