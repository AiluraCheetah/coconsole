//! Public-input metadata generation from analyzed inputs.

use proc_macro2::TokenStream;
use quote::{quote, quote_spanned};
use syn::{Ident, Path, spanned::Spanned};

use super::classify::{option_argument, repeatable_element};
use super::{Input, Kind};

/// Generate the canonical `PublicInput` metadata for analyzed inputs.
pub(crate) fn metadata(inputs: &[Input<'_>], facade: &Path) -> TokenStream {
    let entries = inputs.iter().map(|input| metadata_entry(input, facade));
    quote!(&[#(#entries),*])
}

/// Generate the metadata entry for one analyzed input.
pub(crate) fn metadata_entry(input: &Input<'_>, facade: &Path) -> TokenStream {
    let name = &input.name;
    let mut rules = TokenStream::new();
    let kind = match &input.kind {
        Kind::Positional => quote!(#facade::__internal::InputKind::Positional),
        Kind::Group => {
            let ty = input.ty;
            quote_spanned!(ty.span()=> #facade::__internal::InputKind::Group {
                members: #facade::__internal::ArgumentGroup::<#ty>::inputs(&<#ty>::__COCONSOLE_ARGS),
            })
        }
        Kind::Flag {
            short,
            aliases,
            conflicts,
            requires,
            default,
            switch,
        } => {
            let short = short.as_ref().map_or_else(
                || quote!(::core::option::Option::None),
                |short| quote!(#facade::__internal::ShortFlag::new(#short)),
            );
            let mode = if *switch {
                quote!(Switch)
            } else {
                quote!(Value)
            };
            let repeatable = repeatable_element(input.ty).is_some();
            let required =
                !*switch && option_argument(input.ty).is_none() && default.is_none() && !repeatable;
            if !conflicts.is_empty() || !requires.is_empty() || default.is_some() {
                let default = default.as_ref().map_or_else(
                    || quote!(::core::option::Option::None),
                    |default| quote!(::core::option::Option::Some(#default)),
                );
                rules = quote!(.with_flag_rules(#facade::__internal::FlagRules::new(
                    #default,
                    &[#(#facade::__internal::CommandName::new(#requires)),*],
                    &[#(#facade::__internal::CommandName::new(#conflicts)),*],
                )));
            }
            quote!(#facade::__internal::InputKind::Flag {
                short: #short,
                aliases: &[#(#facade::__internal::CommandName::new(#aliases)),*],
                mode: #facade::__internal::FlagMode::#mode,
                required: #required,
                repeatable: #repeatable,
            })
        }
    };
    let help = input
        .help
        .as_ref()
        .map_or_else(TokenStream::new, |help| quote!(.with_help(#help)));
    quote!(#facade::__internal::PublicInput::new(
        #facade::__internal::CommandName::new(#name),
        #kind,
        #facade::__internal::Validation::None,
    ) #rules #help)
}

/// Validates declared flag rules before any parameter is bound.
pub(crate) fn flag_rules_check(flags: &[&Input<'_>], lookup: &Ident, facade: &Path) -> TokenStream {
    let declared = flags.iter().any(|input| {
        matches!(
            &input.kind,
            Kind::Flag { conflicts, requires, .. }
                if !conflicts.is_empty() || !requires.is_empty()
        )
    });
    if !declared {
        return TokenStream::new();
    }
    let entries: Vec<_> = flags
        .iter()
        .map(|input| metadata_entry(input, facade))
        .collect();
    quote! {
        const __COCONSOLE_FLAG_RULES: &[#facade::__internal::PublicInput<'static>] =
            &[#(#entries),*];
        #facade::__internal::validate_flag_rules(
            __COCONSOLE_FLAG_RULES,
            |name| #lookup(name).is_some(),
        )?;
    }
}
