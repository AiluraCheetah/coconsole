//! Named command reuse: a composition-site declaration pointing at an
//! existing generated descriptor.

use proc_macro2::TokenStream;
use quote::quote;
use syn::{ItemStruct, Result};

use super::options::{ReuseOptions, parse_reuse};
use crate::support;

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

    let ReuseOptions {
        reuse,
        name,
        machine_disabled,
    } = parse_reuse(args, &item.ident)?;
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
