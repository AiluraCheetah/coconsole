//! Generates binding for leaf fields of an explicitly declared argument group.

use proc_macro2::TokenStream;
use quote::quote;
use syn::{Data, DeriveInput, Fields, Ident, LitStr, Result};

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
            let validators = coconsole_validation::macro_support::parse_validate_attribute(
                &field.attrs,
                &field.ty,
            )?;
            Ok(signature::Parameter {
                name: field_name,
                ty: &field.ty,
                source,
                marker,
                validators,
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
    let parsed_local = inputs::fresh_local("parsed");
    let validation_block = if fields.iter().any(|field| !field.validators.is_empty()) {
        let validation = support::validation_path(name.span())?;
        let error_ident = inputs::fresh_local("validation_error");
        let sibling_optional: std::collections::HashMap<String, bool> = fields
            .iter()
            .map(|field| {
                (
                    support::declared_name(field.name).value(),
                    coconsole_validation::macro_support::is_option_type(field.ty),
                )
            })
            .collect();
        let mut statements = Vec::new();
        for field in &fields {
            if field.validators.is_empty() {
                continue;
            }
            let field_name = field.name;
            let canonical = LitStr::new(
                &support::declared_name(field_name).value(),
                field_name.span(),
            );
            let access = quote!(&#parsed_local.#field_name);
            let sibling = |other: &Ident| {
                let key = other
                    .to_string()
                    .strip_prefix("r#")
                    .unwrap_or(&other.to_string())
                    .to_string();
                coconsole_validation::macro_support::SiblingAccess {
                    access: quote!(&#parsed_local.#other),
                    optional: sibling_optional.get(&key).copied().unwrap_or(false),
                }
            };
            let value_ident = inputs::fresh_local("value");
            statements.extend(field.validators.generate_for_binding(
                field_name,
                field.ty,
                &canonical,
                &validation,
                &value_ident,
                &error_ident,
                &access,
                &access,
                &sibling,
            ));
        }
        coconsole_validation::macro_support::command_validation_block(
            statements,
            &validation,
            &facade,
        )
    } else {
        proc_macro2::TokenStream::new()
    };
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
                    let #parsed_local = Self { #(#assignments,)* };
                    #validation_block
                    ::core::result::Result::Ok(#parsed_local)
                });
        }
    })
}
