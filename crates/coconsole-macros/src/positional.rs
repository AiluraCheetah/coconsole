//! Generate positional metadata and a typed parser bridge from the same list.

use std::collections::HashSet;

use proc_macro2::{Span, TokenStream};
use quote::{format_ident, quote, quote_spanned};
use syn::{ItemFn, LitStr, Meta, Path, Result, Type, spanned::Spanned};

use crate::{signature, support};

pub(crate) struct Positional<'a> {
    name: LitStr,
    ty: &'a Type,
}

pub(crate) fn collect<'a>(analysis: &signature::Analysis<'a>) -> Result<Vec<Positional<'a>>> {
    let mut names = HashSet::new();
    let mut positionals = Vec::new();
    for parameter in &analysis.parameters {
        let Some(marker) = parameter.marker else {
            continue;
        };
        if parameter.source != signature::Source::Positional {
            return Err(support::unsupported(
                marker,
                "this command input marker is not implemented yet",
            ));
        }
        if !matches!(marker.meta, Meta::Path(_)) {
            return Err(support::unsupported(
                marker,
                "use bare #[arg] for a required positional",
            ));
        }
        let name = parameter.name.to_string();
        let name = name.strip_prefix("r#").unwrap_or(&name);
        if !names.insert(name.to_owned()) {
            return Err(support::unsupported(
                parameter.name,
                "duplicate positional argument name",
            ));
        }
        positionals.push(Positional {
            name: LitStr::new(name, parameter.name.span()),
            ty: parameter.ty,
        });
    }
    Ok(positionals)
}

pub(crate) fn metadata(inputs: &[Positional<'_>], facade: &Path) -> TokenStream {
    let entries = inputs.iter().map(|input| {
        let name = &input.name;
        quote!(#facade::__internal::PublicInput::new(
            #facade::__internal::CommandName::new(#name),
            #facade::__internal::InputKind::Positional,
            #facade::__internal::Validation::None,
        ))
    });
    quote!(&[#(#entries),*])
}

pub(crate) fn binder(inputs: &[Positional<'_>], facade: &Path) -> TokenStream {
    if inputs.is_empty() {
        return TokenStream::new();
    }
    let values = format_ident!("__coconsole_values", span = Span::mixed_site());
    let types = inputs.iter().map(|input| input.ty);
    let read = inputs.iter().map(|input| {
        let Positional { name, ty } = input;
        quote_spanned!(ty.span()=> #facade::__internal::required_positional::<#ty>(
            #name, #values.next()
        )?)
    });

    quote! {
        #[doc(hidden)]
        pub fn __parse_positionals<'__coconsole>(
            &self,
            #values: impl ::core::iter::IntoIterator<Item = &'__coconsole str>,
        ) -> ::core::result::Result<(#(#types,)*), #facade::__internal::CommandError> {
            let mut #values = ::core::iter::IntoIterator::into_iter(#values);
            let parsed = (#(#read,)*);
            if #values.next().is_some() {
                return ::core::result::Result::Err(
                    #facade::__internal::CommandError::invalid_usage("too many positional arguments"),
                );
            }
            ::core::result::Result::Ok(parsed)
        }
    }
}

pub(crate) fn strip_markers(function: &mut ItemFn) {
    for argument in &mut function.sig.inputs {
        if let syn::FnArg::Typed(argument) = argument {
            argument.attrs.retain(|attr| !attr.path().is_ident("arg"));
        }
    }
}
