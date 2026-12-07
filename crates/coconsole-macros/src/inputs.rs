//! Generate metadata and typed binders from the same analyzed input list.

use std::collections::HashSet;

use proc_macro2::{Span, TokenStream};
use quote::{format_ident, quote, quote_spanned};
use syn::{
    Attribute, Error, Expr, Ident, ItemFn, Lit, LitChar, LitStr, Meta, Path, Result, Type,
    spanned::Spanned,
};

use crate::{signature, support};

pub(crate) struct Input<'a> {
    name: LitStr,
    ty: &'a Type,
    kind: Kind,
}

enum Kind {
    Positional,
    Group,
    Flag {
        short: Option<LitChar>,
        aliases: Vec<LitStr>,
        switch: bool,
    },
}

pub(crate) fn collect<'a>(parameters: &[signature::Parameter<'a>]) -> Result<Vec<Input<'a>>> {
    let mut names = HashSet::new();
    let mut shorts = HashSet::new();
    let mut inputs = Vec::new();
    for parameter in parameters {
        let Some(marker) = parameter.marker else {
            continue;
        };
        let raw = parameter.name.to_string();
        let declared = raw.strip_prefix("r#").unwrap_or(&raw);
        let (spelling, kind, duplicate) = match parameter.source {
            signature::Source::Positional => {
                if !matches!(marker.meta, Meta::Path(_)) {
                    return Err(support::unsupported(
                        marker,
                        "use bare #[arg] for a required positional",
                    ));
                }
                (
                    declared.to_owned(),
                    Kind::Positional,
                    "duplicate positional argument name",
                )
            }
            signature::Source::Flag => {
                let spelling = declared.replace('_', "-");
                if !valid_long_flag(&spelling) {
                    return Err(support::unsupported(
                        parameter.name,
                        "use lowercase snake_case for the named option",
                    ));
                }
                let FlagSpellings { short, aliases } = flag_spellings(marker)?;
                if let Some(short) = &short
                    && !shorts.insert(short.value())
                {
                    return Err(support::unsupported(
                        short,
                        &format!("duplicate short option '-{}'", short.value()),
                    ));
                }
                (
                    spelling,
                    Kind::Flag {
                        short,
                        aliases,
                        switch: is_bool(parameter.ty),
                    },
                    "duplicate effective option name",
                )
            }
            signature::Source::Grouped => {
                if !matches!(marker.meta, Meta::Path(_)) {
                    return Err(support::unsupported(
                        marker,
                        "use bare #[args] for an explicit argument group",
                    ));
                }
                (declared.to_owned(), Kind::Group, "")
            }
            signature::Source::Injected | signature::Source::Globals => continue,
        };
        if !matches!(kind, Kind::Group) && !names.insert(spelling.clone()) {
            return Err(support::unsupported(parameter.name, duplicate));
        }
        inputs.push(Input {
            name: LitStr::new(&spelling, parameter.name.span()),
            ty: parameter.ty,
            kind,
        });
    }
    Ok(inputs)
}

fn valid_long_flag(name: &str) -> bool {
    name.split('-').all(|part| {
        !part.is_empty()
            && part
                .bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
    })
}

#[derive(Default)]
struct FlagSpellings {
    short: Option<LitChar>,
    aliases: Vec<LitStr>,
}

fn flag_spellings(marker: &Attribute) -> Result<FlagSpellings> {
    let mut spellings = FlagSpellings::default();
    let options = match &marker.meta {
        Meta::Path(_) => return Ok(spellings),
        Meta::List(list) => support::parse_options(list.tokens.clone()).map_err(|error| {
            Error::new(
                error.span(),
                "malformed flag options; use #[flag(short = 'x')]",
            )
        })?,
        Meta::NameValue(_) => {
            return Err(support::unsupported(
                marker,
                "use #[flag] or #[flag(short = 'x')]",
            ));
        }
    };
    let mut aliases_seen = false;
    for option in options {
        let Meta::NameValue(pair) = &option else {
            return Err(support::unsupported(
                &option,
                "use an explicit short option: short = 'x'",
            ));
        };
        if pair.path.is_ident("short") {
            if spellings.short.is_some() {
                return Err(support::unsupported(
                    &pair.path,
                    "short option declared more than once",
                ));
            }
            let Expr::Lit(syn::ExprLit {
                lit: Lit::Char(value),
                ..
            }) = &pair.value
            else {
                return Err(support::unsupported(
                    &pair.value,
                    "short option must be one ASCII letter or digit in single quotes",
                ));
            };
            if !value.value().is_ascii_alphanumeric() {
                return Err(support::unsupported(
                    value,
                    "short option must be one ASCII letter or digit",
                ));
            }
            spellings.short = Some(value.clone());
        } else if pair.path.is_ident("aliases") {
            if aliases_seen {
                return Err(support::unsupported(
                    &pair.path,
                    "flag aliases declared more than once",
                ));
            }
            aliases_seen = true;
            let Expr::Array(aliases) = &pair.value else {
                return Err(support::unsupported(
                    &pair.value,
                    "flag aliases must be an array of strings",
                ));
            };
            for alias in &aliases.elems {
                let Expr::Lit(syn::ExprLit {
                    lit: Lit::Str(alias),
                    ..
                }) = alias
                else {
                    return Err(support::unsupported(
                        alias,
                        "flag alias must be a string literal",
                    ));
                };
                if !valid_long_flag(&alias.value()) {
                    return Err(support::unsupported(
                        alias,
                        "flag alias must be lowercase kebab-case without leading dashes",
                    ));
                }
                spellings.aliases.push(alias.clone());
            }
        } else {
            return Err(support::unsupported(
                &pair.path,
                "only 'short' and 'aliases' are supported on #[flag]",
            ));
        }
    }
    Ok(spellings)
}

fn is_bool(ty: &Type) -> bool {
    match ty {
        Type::Group(ty) => is_bool(&ty.elem),
        Type::Paren(ty) => is_bool(&ty.elem),
        Type::Path(path) if path.qself.is_none() => {
            path.path.is_ident("bool")
                || path.path.segments.len() == 3
                    && (path.path.segments[0].ident == "core"
                        || path.path.segments[0].ident == "std")
                    && path.path.segments[1].ident == "primitive"
                    && path.path.segments[2].ident == "bool"
        }
        _ => false,
    }
}

pub(crate) fn metadata(inputs: &[Input<'_>], facade: &Path) -> TokenStream {
    let entries = inputs.iter().map(|input| {
        let name = &input.name;
        let kind = match &input.kind {
            Kind::Positional => quote!(#facade::__internal::InputKind::Positional),
            Kind::Group => {
                let ty = input.ty;
                quote_spanned!(ty.span()=> #facade::__internal::InputKind::Group {
                    members: #facade::__internal::ArgumentGroup::<#ty>::inputs(&<#ty>::__COCONSOLE_ARGS),
                })
            }
            Kind::Flag { short, aliases, switch } => {
                let short = short.as_ref().map_or_else(
                    || quote!(::core::option::Option::None),
                    |short| quote!(#facade::__internal::ShortFlag::new(#short)),
                );
                let mode = if *switch {
                    quote!(Switch)
                } else {
                    quote!(Value)
                };
                quote!(#facade::__internal::InputKind::Flag {
                    short: #short,
                    aliases: &[#(#facade::__internal::CommandName::new(#aliases)),*],
                    mode: #facade::__internal::FlagMode::#mode,
                })
            }
        };
        quote!(#facade::__internal::PublicInput::new(
            #facade::__internal::CommandName::new(#name),
            #kind,
            #facade::__internal::Validation::None,
        ))
    });
    quote!(&[#(#entries),*])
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

pub(crate) fn flag_binder(inputs: &[Input<'_>], facade: &Path) -> TokenStream {
    let inputs: Vec<_> = inputs
        .iter()
        .filter(|input| matches!(input.kind, Kind::Flag { .. }))
        .collect();
    if inputs.is_empty() {
        return TokenStream::new();
    }
    let lookup = format_ident!("__coconsole_flag", span = Span::mixed_site());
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
    let Input { name, ty, kind } = input;
    let span = ty.span();
    match kind {
        Kind::Positional => {
            quote_spanned!(span=> #facade::__internal::required_positional::<#ty>(#name, #pos.next())?)
        }
        Kind::Flag { switch: true, .. } => {
            quote_spanned!(span=> #facade::__internal::flag_switch(#name, #flags(#name))?)
        }
        Kind::Flag { switch: false, .. } => {
            quote_spanned!(span=> #facade::__internal::required_flag::<#ty>(#name, #flags(#name))?)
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
    let types = inputs.iter().map(|input| input.ty);
    let read = inputs
        .iter()
        .map(|input| bind_value(input, facade, &pos, &flags));
    quote! {
        #[doc(hidden)]
        pub fn __parse_inputs<'__coconsole>(
            &self,
            #pos: impl ::core::iter::IntoIterator<Item = &'__coconsole str>,
            mut #flags: impl ::core::ops::FnMut(&str)
                -> ::core::option::Option<#facade::__internal::FlagInput<'__coconsole>>,
        ) -> ::core::result::Result<(#(#types,)*), #facade::__internal::CommandError> {
            let mut #pos = ::core::iter::IntoIterator::into_iter(#pos);
            let parsed = (#(#read,)*);
            if #pos.next().is_some() {
                return ::core::result::Result::Err(
                    #facade::__internal::CommandError::invalid_usage("too many positional arguments"),
                );
            }
            ::core::result::Result::Ok(parsed)
        }
    }
}

pub(crate) fn fresh_local(name: &str) -> Ident {
    format_ident!("__coconsole_{name}", span = Span::mixed_site())
}

pub(crate) fn strip_markers(function: &mut ItemFn) {
    for argument in &mut function.sig.inputs {
        if let syn::FnArg::Typed(argument) = argument {
            argument.attrs.retain(|attr| {
                !(attr.path().is_ident("arg")
                    || attr.path().is_ident("flag")
                    || attr.path().is_ident("args")
                    || attr.path().is_ident("globals"))
            });
        }
    }
}

/// Generate only the approved minimal execution path; other signatures remain
/// valid declarations and retain their typed companion.
pub(crate) fn sync_adapter(
    inputs: &[Input<'_>],
    analysis: &signature::Analysis<'_>,
    facade: &Path,
    handler: &Ident,
) -> TokenStream {
    if analysis.mode != signature::Mode::Sync
        || analysis
            .parameters
            .iter()
            .any(|parameter| parameter.source == signature::Source::Injected)
    {
        return TokenStream::new();
    }

    let input = fresh_local(if inputs.is_empty() {
        "_invocation"
    } else {
        "invocation"
    });
    let arguments = inputs
        .iter()
        .enumerate()
        .map(|(index, _)| fresh_local(&format!("arg_{index}")))
        .collect::<Vec<_>>();
    let mut bind = Vec::new();
    if has_group(inputs) {
        bind.push(quote! {
            let (#(#arguments,)*) = #handler::COMMAND.__parse_inputs(
                #input.positionals(), |name| #input.option(name),
            )?;
        });
    } else {
        let positionals = inputs
            .iter()
            .zip(&arguments)
            .filter_map(|(input, arg)| matches!(input.kind, Kind::Positional).then_some(arg))
            .collect::<Vec<_>>();
        let flags = inputs
            .iter()
            .zip(&arguments)
            .filter_map(|(input, arg)| matches!(input.kind, Kind::Flag { .. }).then_some(arg))
            .collect::<Vec<_>>();
        if !positionals.is_empty() {
            bind.push(quote! {
                let (#(#positionals,)*) = #handler::COMMAND.__parse_positionals(#input.positionals())?;
            });
        }
        if !flags.is_empty() {
            bind.push(quote! {
                let (#(#flags,)*) = #handler::COMMAND.__parse_flags(|name| #input.option(name))?;
            });
        }
    }

    let wants_globals = analysis
        .parameters
        .iter()
        .any(|p| p.source == signature::Source::Globals);
    let globals = fresh_local(if wants_globals { "globals" } else { "_globals" });
    let mut locals = arguments.iter();
    let handler_arguments = analysis.parameters.iter().map(|parameter| {
        if parameter.source == signature::Source::Globals {
            let ty = parameter.ty;
            quote_spanned!(ty.span()=> #facade::__internal::take_globals::<#ty>(#globals)?)
        } else {
            let local = locals.next().expect("local CLI input");
            quote!(#local)
        }
    });

    quote! {
        #[doc(hidden)]
        fn __invoke_sync(
            #input: &#facade::__internal::Invocation,
            #globals: ::core::option::Option<::std::boxed::Box<dyn ::std::any::Any>>,
        ) -> ::core::result::Result<
            ::std::boxed::Box<dyn ::std::any::Any>,
            #facade::__internal::CommandError,
        > {
            #facade::__internal::invoke_native(|| {
                #(#bind)*
                ::core::result::Result::Ok(#handler(#(#handler_arguments),*))
            })
        }
    }
}
