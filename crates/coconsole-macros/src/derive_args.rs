//! Generates binding for leaf fields of an explicitly declared argument group.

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
            let (source, marker) = signature::input_marker(&field.attrs, "Args field")?;
            let field_name = field.ident.as_ref().expect("named field");
            if let (signature::Source::Grouped, Some(marker)) = (&source, marker) {
                return Err(support::unsupported(
                    marker,
                    "nested Args groups are not supported; use #[arg] or #[flag] on a leaf field",
                ));
            }
            if matches!(
                source,
                signature::Source::Injected
                    | signature::Source::Globals
                    | signature::Source::Cancellation
            ) {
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
    let globals = fields.iter().all(|field| field.source == signature::Source::Flag).then(|| quote! {
        /// The generated flag-only declaration for application-wide options.
        pub const GLOBAL_FLAGS: #facade::__internal::GlobalFlags =
            #facade::__internal::generated_globals(Self::__COCONSOLE_ARGS.inputs(), |input| {
                Self::__COCONSOLE_ARGS.bind(&mut ::core::iter::empty(), &mut |name| input.option(name))
                    .map(|value| ::std::boxed::Box::new(value) as ::std::boxed::Box<dyn ::std::any::Any>)
            });
    });
    Ok(quote! {
        impl #name {
            #globals
            #[doc(hidden)]
            pub const __COCONSOLE_ARGS: #facade::__internal::ArgumentGroup<Self> =
                #facade::__internal::generated_args(#metadata, |#pos, #flags| {
                    ::core::result::Result::Ok(Self { #(#assignments,)* })
                });
        }
    })
}
