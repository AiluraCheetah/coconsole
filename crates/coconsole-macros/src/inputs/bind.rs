//! Generates typed binders from analyzed inputs.

use proc_macro2::{Span, TokenStream};
use quote::{format_ident, quote, quote_spanned};
use syn::{Ident, Path, Type, spanned::Spanned};

use super::metadata_gen::metadata_entry;
use super::{Input, Kind, option_argument, repeatable_element};
use crate::support::fresh_local;

/// The trailing-positionals rejection shared by both binders.
fn too_many_positionals(values: &Ident, facade: &Path) -> TokenStream {
    quote! {
        if #values.next().is_some() {
            return ::core::result::Result::Err(
                #facade::__internal::CommandError::invalid_usage("too many positional arguments"),
            );
        }
    }
}

pub(crate) fn positional_binder(inputs: &[Input<'_>], facade: &Path) -> TokenStream {
    let inputs: Vec<_> = inputs
        .iter()
        .filter(|input| matches!(input.kind, Kind::Positional))
        .collect();
    if inputs.is_empty() {
        return TokenStream::new();
    }
    let values = format_ident!("__coconsole_values", span = Span::mixed_site());
    let types = inputs.iter().map(|input| input.ty);
    let read = inputs
        .iter()
        .map(|input| bind_value(input, facade, &values, &values));
    let too_many = too_many_positionals(&values, facade);

    quote! {
        #[doc(hidden)]
        pub fn __parse_positionals<'__coconsole>(
            &self,
            #values: impl ::core::iter::IntoIterator<Item = &'__coconsole str>,
        ) -> ::core::result::Result<(#(#types,)*), #facade::__internal::CommandError> {
            let mut #values = ::core::iter::IntoIterator::into_iter(#values);
            let parsed = (#(#read,)*);
            #too_many
            ::core::result::Result::Ok(parsed)
        }
    }
}

pub(crate) fn flag_binder(inputs: &[Input<'_>], facade: &Path) -> TokenStream {
    let inputs: Vec<_> = inputs
        .iter()
        .filter(|input| matches!(input.kind, Kind::Flag { .. }))
        .collect();
    if inputs.is_empty() {
        return TokenStream::new();
    }
    let lookup = format_ident!("__coconsole_flag", span = Span::mixed_site());
    let check = flag_rules_check(&inputs, &lookup, facade);
    let types = inputs.iter().map(|input| input.ty);
    let values = inputs
        .iter()
        .map(|input| bind_value(input, facade, &lookup, &lookup));
    quote! {
        #[doc(hidden)]
        pub fn __parse_flags<'__coconsole>(
            &self,
            mut #lookup: impl ::core::ops::FnMut(&str)
                -> ::core::option::Option<#facade::__internal::FlagInput<'__coconsole>>,
        ) -> ::core::result::Result<(#(#types,)*), #facade::__internal::CommandError> {
            #check
            ::core::result::Result::Ok((#(#values,)*))
        }
    }
}

pub(crate) fn bind_value(
    input: &Input<'_>,
    facade: &Path,
    pos: &Ident,
    flags: &Ident,
) -> TokenStream {
    let Input {
        name,
        ty,
        kind,
        help: _,
    } = input;
    let span = ty.span();
    match kind {
        Kind::Positional => {
            quote_spanned!(span=> #facade::__internal::required_positional::<#ty>(#name, #pos.next())?)
        }
        Kind::Flag { switch: true, .. } => {
            quote_spanned!(span=> #facade::__internal::flag_switch(#name, #flags(#name))?)
        }
        Kind::Flag {
            switch: false,
            default,
            ..
        } => {
            // One table for repeatable and single flags: the element
            // type and the three callee names are the only differences.
            // A defaulted `Option` keeps the `?` inside `Some(...)`.
            let (generic, defaulted, optional, plain): (&Type, &str, &str, &str) =
                match repeatable_element(ty) {
                    Some(element) => (
                        element,
                        "defaulted_repeatable_flag",
                        "optional_repeatable_flag",
                        "repeatable_flag",
                    ),
                    None => (
                        option_argument(ty).unwrap_or(ty),
                        "defaulted_flag",
                        "optional_flag",
                        "required_flag",
                    ),
                };
            let wrap_some = option_argument(ty).is_some() && default.is_some();
            let defaulted = format_ident!("{defaulted}");
            let optional = format_ident!("{optional}");
            let plain = format_ident!("{plain}");
            let flag_call = match default {
                Some(default) => quote_spanned!(span=>
                    #facade::__internal::#defaulted::<#generic>(#name, #default, #flags(#name))?
                ),
                None if option_argument(ty).is_some() => quote_spanned!(span=>
                    #facade::__internal::#optional::<#generic>(#name, #flags(#name))?
                ),
                None => quote_spanned!(span=>
                    #facade::__internal::#plain::<#generic>(#name, #flags(#name))?
                ),
            };
            if wrap_some {
                quote_spanned!(span=> ::core::option::Option::Some(#flag_call))
            } else {
                flag_call
            }
        }
        Kind::Group => {
            quote_spanned!(span=> #facade::__internal::ArgumentGroup::<#ty>::bind(
                &<#ty>::__COCONSOLE_ARGS, &mut #pos, &mut #flags
            )?)
        }
    }
}

pub(crate) fn has_group(inputs: &[Input<'_>]) -> bool {
    inputs.iter().any(|input| matches!(input.kind, Kind::Group))
}

/// Emits const assertions that no input conflicts with an earlier CLI name or short option.
pub(crate) fn check_group_scope(inputs: &[Input<'_>], facade: &Path) -> TokenStream {
    if !has_group(inputs) {
        return TokenStream::new();
    }
    let checks = inputs.iter().enumerate().skip(1).map(|(index, input)| {
        let name = &input.name;
        quote_spanned! {name.span()=>
            const _: () = ::core::assert!(
                !#facade::__internal::input_conflicts_with_previous(INPUTS, #index),
                ::core::concat!("input declaration '", #name, "' conflicts with an earlier CLI name or short option"),
            );
        }
    });
    quote!(#(#checks)*)
}

pub(crate) fn group_binder(inputs: &[Input<'_>], facade: &Path) -> TokenStream {
    let pos = fresh_local("pos");
    let flags = fresh_local("flags");
    let member_flags: Vec<&Input<'_>> = inputs
        .iter()
        .filter(|input| matches!(input.kind, Kind::Flag { .. }))
        .collect();
    let check = flag_rules_check(&member_flags, &flags, facade);
    let types = inputs.iter().map(|input| input.ty);
    let read = inputs
        .iter()
        .map(|input| bind_value(input, facade, &pos, &flags));
    let too_many = too_many_positionals(&pos, facade);
    quote! {
        #[doc(hidden)]
        pub fn __parse_inputs<'__coconsole>(
            &self,
            #pos: impl ::core::iter::IntoIterator<Item = &'__coconsole str>,
            mut #flags: impl ::core::ops::FnMut(&str)
                -> ::core::option::Option<#facade::__internal::FlagInput<'__coconsole>>,
        ) -> ::core::result::Result<(#(#types,)*), #facade::__internal::CommandError> {
            let mut #pos = ::core::iter::IntoIterator::into_iter(#pos);
            #check
            let parsed = (#(#read,)*);
            #too_many
            ::core::result::Result::Ok(parsed)
        }
    }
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
