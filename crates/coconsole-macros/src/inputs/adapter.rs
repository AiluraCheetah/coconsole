//! Generated sync/async adapters invoking handlers from bound inputs.

use std::collections::HashMap;

use proc_macro2::TokenStream;
use quote::quote;
use syn::{Ident, LitStr, Path, Result};

use super::{Input, Kind, fresh_local, has_group};
use crate::service::{DepOwnership, dependency_kind, shared_assertion};
use crate::signature;
use crate::support;

/// Sync invocation adapter; empty for async handlers.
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

/// Async invocation adapter; empty for sync handlers.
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

/// Generate the invocation adapter body for one execution mode.
fn adapter_impl(
    inputs: &[Input<'_>],
    analysis: &signature::Analysis<'_>,
    facade: &Path,
    handler: &Ident,
    asynchronous: bool,
) -> Result<TokenStream> {
    let services = fresh_local("services");
    let cancellation = fresh_local("cancellation");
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
        let dep_name = support::declared_name(parameter.name);
        handler_roots.push(dep_name.clone());
        if ownership == DepOwnership::Shared {
            assertions.push(shared_assertion(parameter.ty, kind, &service_ty));
        }
        resolutions.push(crate::dependency::resolve_binding(
            facade,
            &services,
            &found,
            &local,
            &dep_name,
            parameter.ty,
            kind,
            &service_ty,
            ownership,
            asynchronous,
        ));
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
    let bind = cli_bind(inputs, handler, &input, &arguments);

    // Direct-parameter validation (`#[validate(...)]` on #[arg]/#[flag]
    // parameters) runs after binding, before services resolve or the
    // handler is invoked. Grouped inputs validate inside their Args
    // bind, so they carry no direct validators here.
    let direct_parameters: Vec<&signature::Parameter<'_>> = analysis
        .parameters
        .iter()
        .filter(|parameter| {
            matches!(
                parameter.source,
                signature::Source::Positional
                    | signature::Source::Flag
                    | signature::Source::Grouped
            )
        })
        .collect();
    let validation_block = if direct_parameters
        .iter()
        .any(|parameter| !parameter.validators.is_empty())
    {
        let validation = support::validation_path(handler.span())?;
        let error_ident = fresh_local("validation_error");
        let value_ident = fresh_local("value");
        let mut locals_by_name: HashMap<String, (Ident, bool)> = HashMap::new();
        for (parameter, local) in direct_parameters.iter().zip(&arguments) {
            let key = parameter
                .name
                .to_string()
                .strip_prefix("r#")
                .unwrap_or(&parameter.name.to_string())
                .to_string();
            let optional = coconsole_validation::macro_support::is_option_type(parameter.ty);
            locals_by_name.insert(key, (local.clone(), optional));
        }
        let mut statements = Vec::new();
        for (parameter, local) in direct_parameters.iter().zip(&arguments) {
            if parameter.validators.is_empty() {
                continue;
            }
            let declared = support::declared_name(parameter.name);
            let canonical = LitStr::new(&declared.value(), parameter.name.span());
            let access = quote!(&#local);
            let sibling = |other: &Ident| {
                let key = other
                    .to_string()
                    .strip_prefix("r#")
                    .unwrap_or(&other.to_string())
                    .to_string();
                match locals_by_name.get(&key) {
                    Some((local, optional)) => coconsole_validation::macro_support::SiblingAccess {
                        access: quote!(&#local),
                        optional: *optional,
                    },
                    None => coconsole_validation::macro_support::SiblingAccess {
                        access: quote!(&#other),
                        optional: false,
                    },
                }
            };
            statements.extend(parameter.validators.generate_for_binding(
                parameter.name,
                parameter.ty,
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
            facade,
        )
    } else {
        TokenStream::new()
    };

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
    let output_mode = fresh_local("output_mode");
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
            signature::Source::Cancellation => quote!(#cancellation.clone()),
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

    let handler_name = support::declared_name(handler);
    let sync_precheck = crate::dependency::sync_precheck(
        facade,
        &services,
        &handler_name,
        &handler_roots,
        asynchronous,
    );

    if asynchronous {
        // Opted-in globals are bound before the `Send` future captures them:
        // the boxed value is not `Send`. A failed downcast reports at binding.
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
                #cancellation: #facade::__internal::CancellationToken,
                #output_mode: #facade::__internal::OutputMode,
            ) -> ::core::pin::Pin<::std::boxed::Box<dyn ::core::future::Future<Output = ::core::result::Result<::std::boxed::Box<dyn ::core::any::Any>, #facade::__internal::CommandError>> + ::core::marker::Send + 'a>> {
                let mut #globals_opt = #globals;
                #globals_prebound
                ::std::boxed::Box::pin(async move {
                    #(#assertions)*
                    #facade::__internal::invoke_native_async_with_mode(#output_mode, || async move {
                        #(#bind)*
                        #globals_unpack
                        #validation_block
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
            #cancellation: #facade::__internal::CancellationToken,
            #output_mode: #facade::__internal::OutputMode,
        ) -> ::core::result::Result<
            ::std::boxed::Box<dyn ::std::any::Any>,
            #facade::__internal::CommandError,
        > {
            #(#assertions)*
            #facade::__internal::invoke_native_with_mode(#output_mode, || {
                #(#bind)*
                #globals_stmt
                #validation_block
                #sync_precheck
                #(#resolutions)*
                ::core::result::Result::Ok(#handler(#(#handler_arguments),*))
            })
        }
    })
}

/// Binds CLI inputs through the handler's generated parsers (group
/// inputs go through the single `__parse_inputs` entry).
fn cli_bind(
    inputs: &[Input<'_>],
    handler: &Ident,
    input: &Ident,
    arguments: &[Ident],
) -> Vec<TokenStream> {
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
            .zip(arguments)
            .filter_map(|(input, arg)| matches!(input.kind, Kind::Positional).then_some(arg))
            .collect::<Vec<_>>();
        let flags = inputs
            .iter()
            .zip(arguments)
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
    bind
}
