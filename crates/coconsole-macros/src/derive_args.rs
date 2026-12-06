//! Generate binding for leaf fields of an explicitly declared argument group.

use proc_macro2::TokenStream;
use quote::quote;
use syn::{Data, DeriveInput, Fields, Result};

use crate::{inputs, signature, support};

pub(crate) fn expand(item: DeriveInput) -> Result<TokenStream> {
    let name = &item.ident;
    let Data::Struct(data) = &item.data else {
        return Err(support::unsupported(
            name,
            "Args requires a struct with named fields",
        ));
    };
    let Fields::Named(fields) = &data.fields else {
        return Err(support::unsupported(
            name,
            "Args requires a struct with named fields",
        ));
    };
    if fields.named.is_empty() {
        return Err(support::unsupported(
            &data.fields,
            "Args requires at least one field",
        ));
    }
    if !item.generics.params.is_empty() || item.generics.where_clause.is_some() {
        return Err(support::unsupported(
            &item.generics,
            "generic Args structs are not supported yet",
        ));
    }

    let fields = fields
        .named
        .iter()
        .map(|field| {
            let (source, marker) = signature::input_marker(&field.attrs)?;
            let field_name = field.ident.as_ref().expect("named field");
            if source == signature::Source::Grouped {
                return Err(support::unsupported(
                    field_name,
                    "nested Args groups are not supported",
                ));
            }
            if source == signature::Source::Injected {
                return Err(support::unsupported(
                    field_name,
                    "Args fields require #[arg] or #[flag]",
                ));
            }
            signature::require_explicit_type(&field.ty)?;
            Ok(signature::Parameter {
                name: field_name,
                ty: &field.ty,
                source,
                marker,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    let items = inputs::collect(&fields)?;
    let facade = support::facade_path(name.span())?;
    let metadata = inputs::metadata(&items, &facade);
    let pos = inputs::fresh_local("pos");
    let flags = inputs::fresh_local("flags");
    let assignments = fields.iter().zip(&items).map(|(field, item)| {
        let name = &field.name;
        let bind = inputs::bind_value(item, &facade, &pos, &flags);
        quote!(#name: #bind)
    });
    Ok(quote! {
        impl #facade::__internal::DerivedArgs for #name {
            const INPUTS: &'static [#facade::__internal::PublicInput<'static>] = #metadata;

            fn __bind<'__coconsole>(
                #pos: &mut impl ::core::iter::Iterator<Item = &'__coconsole str>,
                #flags: &mut impl ::core::ops::FnMut(&str)
                    -> ::core::option::Option<#facade::__internal::FlagInput<'__coconsole>>,
            ) -> ::core::result::Result<Self, #facade::__internal::CommandError> {
                ::core::result::Result::Ok(Self { #(#assignments,)* })
            }
        }
    })
}
