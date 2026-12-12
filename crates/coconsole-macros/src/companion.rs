//! Companion-module scaffolding shared by the command/hook attributes:
//! the gated `mod <name>` holding the descriptor const and the hidden
//! `Declaration` struct, plus its gated inherent impl.

use proc_macro2::TokenStream;
use quote::quote;
use syn::{Ident, Visibility};

/// Emits the companion module and declaration impl. Callers supply the
/// descriptor const (`head`) and the impl body (`body`); gate forwarding
/// and the hidden `Declaration` struct are shared.
pub(crate) fn emit(
    vis: &Visibility,
    name: &Ident,
    gates: &[TokenStream],
    head: TokenStream,
    body: TokenStream,
) -> TokenStream {
    quote! {
        #(#gates)*
        #vis mod #name {
            #head

            #[doc(hidden)]
            pub struct Declaration {
                _private: (),
            }
        }

        #(#gates)*
        impl #name::Declaration {
            #body
        }
    }
}
