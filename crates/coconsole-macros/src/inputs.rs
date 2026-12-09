//! Generate metadata and typed binders from the same analyzed input list.

use proc_macro2::{Span, TokenStream};
use quote::{format_ident, quote, quote_spanned};
use syn::{
    Attribute, Error, Expr, GenericArgument, Ident, ItemFn, Lit, LitChar, LitStr, Meta, Path,
    PathArguments, Result, Type, spanned::Spanned,
};

use crate::{
    service::{DepKind, DepOwnership, dependency_kind, is_dyn_trait, shared_assertion},
    signature, support,
};

pub(crate) struct Input<'a> {
    name: LitStr,
    ty: &'a Type,
    kind: Kind,
    help: Option<LitStr>,
}

enum Kind {
    Positional,
    Group,
    Flag {
        short: Option<LitChar>,
        aliases: Vec<LitStr>,
        conflicts: Vec<LitStr>,
        requires: Vec<LitStr>,
        default: Option<LitStr>,
        switch: bool,
    },
}

mod collect_impl;

pub(crate) use collect_impl::collect;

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
    conflicts: Vec<LitStr>,
    requires: Vec<LitStr>,
    default: Option<LitStr>,
    help: Option<LitStr>,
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
    let mut conflicts_seen = false;
    let mut requires_seen = false;
    let mut default_seen = false;
    let mut help_seen = false;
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
            spellings.aliases = lit_string_list(pair, "alias", "aliases")?;
        } else if pair.path.is_ident("conflicts") {
            if conflicts_seen {
                return Err(support::unsupported(
                    &pair.path,
                    "flag conflicts declared more than once",
                ));
            }
            conflicts_seen = true;
            spellings.conflicts = lit_string_list(pair, "conflict", "conflicts")?;
        } else if pair.path.is_ident("requires") {
            if requires_seen {
                return Err(support::unsupported(
                    &pair.path,
                    "flag requirements declared more than once",
                ));
            }
            requires_seen = true;
            spellings.requires = lit_string_list(pair, "requirement", "requirements")?;
        } else if pair.path.is_ident("default") {
            if default_seen {
                return Err(support::unsupported(
                    &pair.path,
                    "flag default declared more than once",
                ));
            }
            default_seen = true;
            spellings.default = Some(default_literal(pair)?);
        } else if pair.path.is_ident("help") {
            if help_seen {
                return Err(support::unsupported(
                    &pair.path,
                    "help option declared more than once",
                ));
            }
            help_seen = true;
            let Expr::Lit(syn::ExprLit {
                lit: Lit::Str(value),
                ..
            }) = &pair.value
            else {
                return Err(support::unsupported(
                    &pair.value,
                    "help text must be a string literal",
                ));
            };
            spellings.help = Some(value.clone());
        } else {
            return Err(support::unsupported(
                &pair.path,
                "only 'short', 'aliases', 'conflicts', 'requires', 'default' and 'help' are supported on #[flag]",
            ));
        }
    }
    Ok(spellings)
}

fn default_literal(pair: &syn::MetaNameValue) -> Result<LitStr> {
    let Expr::Lit(syn::ExprLit { lit, .. }) = &pair.value else {
        return Err(support::unsupported(
            &pair.value,
            "flag default must be a string, integer, float or boolean literal",
        ));
    };
    let raw = match lit {
        Lit::Str(value) => value.value(),
        Lit::Int(value) => value.base10_digits().to_owned(),
        Lit::Float(value) => value.base10_digits().to_owned(),
        Lit::Bool(value) => value.value.to_string(),
        _ => {
            return Err(support::unsupported(
                &pair.value,
                "flag default must be a string, integer, float or boolean literal",
            ));
        }
    };
    Ok(LitStr::new(&raw, pair.value.span()))
}

/// The binding type inside `Option<T>`, when the whole type is that path.
fn option_argument(ty: &Type) -> Option<&Type> {
    let Type::Path(path) = support::ungroup(ty) else {
        return None;
    };
    if path.qself.is_some() {
        return None;
    }
    let segments = &path.path.segments;
    let is_option = (segments.len() == 1 && segments[0].ident == "Option")
        || (segments.len() == 3
            && (segments[0].ident == "core" || segments[0].ident == "std")
            && segments[1].ident == "option"
            && segments[2].ident == "Option");
    if !is_option {
        return None;
    }
    let PathArguments::AngleBracketed(arguments) = &segments.last()?.arguments else {
        return None;
    };
    match arguments.args.first()? {
        GenericArgument::Type(inner) if arguments.args.len() == 1 => Some(inner),
        _ => None,
    }
}

fn lit_string_list(pair: &syn::MetaNameValue, singular: &str, plural: &str) -> Result<Vec<LitStr>> {
    let Expr::Array(items) = &pair.value else {
        return Err(support::unsupported(
            &pair.value,
            &format!("flag {plural} must be an array of strings"),
        ));
    };
    let mut values = Vec::new();
    for item in &items.elems {
        let Expr::Lit(syn::ExprLit {
            lit: Lit::Str(value),
            ..
        }) = item
        else {
            return Err(support::unsupported(
                item,
                &format!("flag {singular} must be a string literal"),
            ));
        };
        if !valid_long_flag(&value.value()) {
            return Err(support::unsupported(
                value,
                &format!("flag {singular} must be lowercase kebab-case without leading dashes"),
            ));
        }
        values.push(value.clone());
    }
    Ok(values)
}

fn is_bool(ty: &Type) -> bool {
    match support::ungroup(ty) {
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
    let entries = inputs.iter().map(|input| metadata_entry(input, facade));
    quote!(&[#(#entries),*])
}

fn metadata_entry(input: &Input<'_>, facade: &Path) -> TokenStream {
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
            let required = !*switch && option_argument(input.ty).is_none() && default.is_none();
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

/// Validate declared flag rules before any parameter is bound.
fn flag_rules_check(flags: &[&Input<'_>], lookup: &Ident, facade: &Path) -> TokenStream {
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
        } => match (option_argument(ty), default) {
            (Some(inner), Some(default)) => quote_spanned!(span=>
                ::core::result::Result::Ok(::core::option::Option::Some(
                    #facade::__internal::defaulted_flag::<#inner>(#name, #default, #flags(#name))?
                ))
            ),
            (Some(inner), None) => quote_spanned!(span=>
                #facade::__internal::optional_flag::<#inner>(#name, #flags(#name))?
            ),
            (None, Some(default)) => quote_spanned!(span=>
                #facade::__internal::defaulted_flag::<#ty>(#name, #default, #flags(#name))?
            ),
            (None, None) => quote_spanned!(span=>
                #facade::__internal::required_flag::<#ty>(#name, #flags(#name))?
            ),
        },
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
    let member_flags: Vec<&Input<'_>> = inputs
        .iter()
        .filter(|input| matches!(input.kind, Kind::Flag { .. }))
        .collect();
    let check = flag_rules_check(&member_flags, &flags, facade);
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
            #check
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

/// Generate the approved execution path; other signatures remain valid
/// declarations. Unannotated params resolve from the frozen registry
/// (owned=transient, `Arc`=singleton, `Arc<dyn>`=binding, `Option`=optional);
/// async handlers resolve through the async paths when polled.
pub(crate) fn sync_adapter(
    inputs: &[Input<'_>],
    analysis: &signature::Analysis<'_>,
    facade: &Path,
    handler: &Ident,
) -> Result<TokenStream> {
    if analysis.mode != signature::Mode::Sync {
        return Ok(TokenStream::new());
    }
    adapter_impl(inputs, analysis, facade, handler, false)
}

pub(crate) fn async_adapter(
    inputs: &[Input<'_>],
    analysis: &signature::Analysis<'_>,
    facade: &Path,
    handler: &Ident,
) -> Result<TokenStream> {
    if analysis.mode != signature::Mode::Async {
        return Ok(TokenStream::new());
    }
    adapter_impl(inputs, analysis, facade, handler, true)
}

/// Base resolution method and trait-generic flag for one dependency shape.
fn dependency_base(
    kind: DepKind,
    ownership: DepOwnership,
    dyn_trait: bool,
) -> (&'static str, bool) {
    match (kind, ownership, dyn_trait) {
        (DepKind::Required, DepOwnership::Owned, _) => ("resolve_transient_erased", false),
        (DepKind::Required, DepOwnership::Shared, false) => ("resolve_singleton_erased", false),
        (DepKind::Required, DepOwnership::Shared, true) => ("resolve_singleton_trait", true),
        (DepKind::Optional, DepOwnership::Owned, _) => ("resolve_optional_transient_erased", false),
        (DepKind::Optional, DepOwnership::Shared, false) => {
            ("resolve_optional_singleton_erased", false)
        }
        (DepKind::Optional, DepOwnership::Shared, true) => {
            ("resolve_optional_singleton_trait", true)
        }
    }
}

fn adapter_impl(
    inputs: &[Input<'_>],
    analysis: &signature::Analysis<'_>,
    facade: &Path,
    handler: &Ident,
    asynchronous: bool,
) -> Result<TokenStream> {
    let services = fresh_local("services");
    let found = fresh_local("services_found");
    let mut assertions = Vec::new();
    let mut resolutions = Vec::new();
    let mut injected_locals: Vec<Option<Ident>> = Vec::new();
    let mut handler_roots: Vec<LitStr> = Vec::new();
    for (index, parameter) in analysis.parameters.iter().enumerate() {
        if parameter.source != signature::Source::Injected {
            injected_locals.push(None);
            continue;
        }
        let local = fresh_local(&format!("injected_{index}"));
        injected_locals.push(Some(local.clone()));
        let (kind, service_ty, ownership) = dependency_kind(parameter.ty)?;
        let raw = parameter.name.to_string();
        let declared = raw.strip_prefix("r#").unwrap_or(&raw);
        let dep_name = LitStr::new(declared, parameter.name.span());
        handler_roots.push(dep_name.clone());
        if ownership == DepOwnership::Shared {
            assertions.push(shared_assertion(parameter.ty, kind, &service_ty));
        }
        let identity = quote! {
            #facade::__internal::ServiceIdentity::<#service_ty>::new(#dep_name)
        };
        // Erase trait failures first (not necessarily Send + Sync).
        let map_err = if is_dyn_trait(&service_ty) {
            quote! {
                |error| #facade::__internal::resolve_service_error(
                    #facade::__internal::erase_trait_resolution_error(error),
                )
            }
        } else {
            quote! {
                |error| #facade::__internal::resolve_service_error(error)
            }
        };
        let full_ty = parameter.ty;
        // Async dispatch is by the binding's registered resolver (see
        // `resolve_singleton_trait_async`), never by the trait object's
        // written bounds: supertrait-inherited `Send + Sync` and plain
        // `dyn Trait` under a sync constructor both resolve correctly.
        let use_async = asynchronous;
        let await_suffix = if use_async {
            quote!(.await)
        } else {
            TokenStream::new()
        };
        // One call shape serves every dependency kind: the mode only
        // selects the `_async` method suffix and the trailing `.await`.
        let (base, trait_bound) = dependency_base(kind, ownership, is_dyn_trait(&service_ty));
        let method = if use_async {
            format_ident!("{base}_async")
        } else {
            format_ident!("{base}")
        };
        let args = if trait_bound {
            quote!(::<#service_ty>(#dep_name))
        } else {
            quote!((#identity))
        };
        let call = quote!(.#method #args #await_suffix);
        let resolve = match kind {
            DepKind::Required => quote! {
                let #local: #full_ty = #services
                    .ok_or_else(|| #facade::__internal::missing_service_registry(#dep_name))?
                    #call
                    .map_err(#map_err)?;
            },
            DepKind::Optional => quote! {
                let #local: #full_ty = match #services {
                    ::core::option::Option::Some(#found) => #found
                        #call
                        .map_err(#map_err)?,
                    ::core::option::Option::None => ::core::option::Option::None,
                };
            },
        };
        resolutions.push(resolve);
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
    let globals_value = fresh_local("globals_value");
    let globals_result = fresh_local("globals_result");
    let globals_opt = fresh_local("globals_opt");
    let globals_param = analysis
        .parameters
        .iter()
        .find(|p| p.source == signature::Source::Globals);
    let globals_stmt = match globals_param {
        Some(parameter) => {
            let ty = parameter.ty;
            quote! {
                let #globals_value = #facade::__internal::take_globals::<#ty>(#globals)?;
            }
        }
        None => TokenStream::new(),
    };
    let mut locals = arguments.iter();
    let handler_arguments = analysis
        .parameters
        .iter()
        .enumerate()
        .map(|(index, parameter)| match parameter.source {
            signature::Source::Globals => quote!(#globals_value),
            signature::Source::Injected => {
                let local = injected_locals[index]
                    .as_ref()
                    .expect("injected parameter local");
                quote!(#local)
            }
            _ => {
                let local = locals.next().expect("local CLI input");
                quote!(#local)
            }
        })
        .collect::<Vec<_>>();

    let handler_raw = handler.to_string();
    let handler_name = LitStr::new(
        handler_raw.strip_prefix("r#").unwrap_or(&handler_raw),
        handler.span(),
    );
    let sync_precheck = if asynchronous || handler_roots.is_empty() {
        TokenStream::new()
    } else {
        quote! {
            #facade::__internal::validate_sync_handler(
                #services,
                #handler_name,
                &[#(#handler_roots),*],
            )?;
        }
    };

    if asynchronous {
        // Bind opted-in globals before the `Send` future captures them: the
        // boxed value is not `Send`. A failed downcast reports at binding.
        let globals_prebound = if wants_globals {
            let ty = globals_param.expect("globals parameter").ty;
            quote! {
                let #globals_result =
                    #facade::__internal::take_globals::<#ty>(::core::mem::take(&mut #globals_opt));
            }
        } else {
            TokenStream::new()
        };
        let globals_unpack = if wants_globals {
            quote! {
                let #globals_value = match #globals_result {
                    ::core::result::Result::Ok(value) => value,
                    ::core::result::Result::Err(error) => return ::core::result::Result::Err(error),
                };
            }
        } else {
            TokenStream::new()
        };
        return Ok(quote! {
            #[doc(hidden)]
            fn __invoke_async<'a>(
                #input: &'a #facade::__internal::Invocation,
                #globals: ::core::option::Option<::std::boxed::Box<dyn ::std::any::Any>>,
                #services: ::core::option::Option<&'a #facade::__internal::FrozenServices>,
            ) -> ::core::pin::Pin<::std::boxed::Box<dyn ::core::future::Future<Output = ::core::result::Result<::std::boxed::Box<dyn ::core::any::Any>, #facade::__internal::CommandError>> + ::core::marker::Send + 'a>> {
                let mut #globals_opt = #globals;
                #globals_prebound
                ::std::boxed::Box::pin(async move {
                    #(#assertions)*
                    #facade::__internal::invoke_native_async(|| async move {
                        #(#bind)*
                        #globals_unpack
                        #(#resolutions)*
                        ::core::result::Result::Ok(#handler(#(#handler_arguments),*).await)
                    }).await
                })
            }
        });
    }

    Ok(quote! {
        #[doc(hidden)]
        fn __invoke_sync(
            #input: &#facade::__internal::Invocation,
            #globals: ::core::option::Option<::std::boxed::Box<dyn ::std::any::Any>>,
            #services: ::core::option::Option<&#facade::__internal::FrozenServices>,
        ) -> ::core::result::Result<
            ::std::boxed::Box<dyn ::std::any::Any>,
            #facade::__internal::CommandError,
        > {
            #(#assertions)*
            #facade::__internal::invoke_native(|| {
                #(#bind)*
                #globals_stmt
                #sync_precheck
                #(#resolutions)*
                ::core::result::Result::Ok(#handler(#(#handler_arguments),*))
            })
        }
    })
}

#[cfg(test)]
mod tests {
    use syn::Type;

    use super::is_bool;

    #[test]
    fn grouped_bool_stays_bool() {
        for source in ["bool", "(bool)", "((bool))", "std::primitive::bool"] {
            let ty: Type = syn::parse_str(source).expect("fixture type");
            assert!(is_bool(&ty), "{source}");
        }
        let other: Type = syn::parse_str("u32").expect("fixture type");
        assert!(!is_bool(&other));
    }
}
