//! Generated sync/async adapters invoking handlers from bound inputs.

use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::{Ident, LitStr, Path, Result};

use super::{Input, Kind, fresh_local, has_group};
use crate::service::{DepKind, DepOwnership, dependency_kind, is_dyn_trait, shared_assertion};
use crate::signature;

/// Generates the execution path; other signatures remain valid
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

/// Generate the asynchronous invocation adapter (empty for sync handlers).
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

/// Returns the base resolution method and trait-generic flag for one dependency shape.
pub(crate) fn dependency_base(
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

/// Generate the invocation adapter body for one execution mode.
pub(crate) fn adapter_impl(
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
        // Trait failures are erased first (not necessarily Send + Sync).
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
                #sync_precheck
                #(#resolutions)*
                ::core::result::Result::Ok(#handler(#(#handler_arguments),*))
            })
        }
    })
}
