//! The erased hook adapter: dependency resolution and invocation.

use proc_macro2::TokenStream;
use quote::{format_ident, quote, quote_spanned};
use syn::{Ident, LitStr, Path};

use super::analyze::HookParameter;
use crate::inputs;
use crate::service::{DepKind, DepOwnership, dependency_kind, is_dyn_trait, shared_assertion};

/// Generates the erased adapter for one hook. A `#[cancellation]`
/// parameter receives a clone of the adapter's token argument and
/// bypasses registry resolution and the sync precheck; sync hooks run
/// the sync-handler precheck before any service is constructed.
pub(super) fn adapter(
    params: &[HookParameter],
    facade: &Path,
    handler: &Ident,
    handler_name: &LitStr,
    asynchronous: bool,
    infallible: bool,
) -> syn::Result<TokenStream> {
    let services = inputs::fresh_local("services");
    let cancellation = inputs::fresh_local("cancellation");
    let found = inputs::fresh_local("services_found");
    let mut assertions = Vec::new();
    let mut resolutions = Vec::new();
    let mut locals: Vec<TokenStream> = Vec::new();
    let mut roots = Vec::new();
    for (
        index,
        HookParameter {
            name: param_name,
            ty: full_ty,
            cancellation: is_cancellation,
        },
    ) in params.iter().enumerate()
    {
        if *is_cancellation {
            locals.push(quote!(#cancellation.clone()));
            continue;
        }
        let local = inputs::fresh_local(&format!("injected_{index}"));
        locals.push(quote!(#local));
        let (kind, service_ty, ownership) = dependency_kind(full_ty)?;
        let raw = param_name.to_string();
        let declared = raw.strip_prefix("r#").unwrap_or(&raw);
        let dep_name = LitStr::new(declared, param_name.span());
        roots.push(dep_name.clone());
        if ownership == DepOwnership::Shared {
            assertions.push(shared_assertion(full_ty, kind, &service_ty));
        }
        let identity = quote! {
            #facade::__internal::ServiceIdentity::<#service_ty>::new(#dep_name)
        };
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
        let (base, trait_bound) =
            inputs::dependency_base(kind, ownership, is_dyn_trait(&service_ty));
        let method = if asynchronous {
            format_ident!("{base}_async")
        } else {
            format_ident!("{base}")
        };
        let await_suffix = if asynchronous {
            quote!(.await)
        } else {
            TokenStream::new()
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

    // Infallible hooks return `()`; the call is wrapped so the adapter
    // still yields `Result<(), CommandError>`.
    let call = quote!(#handler(#(#locals),*));
    let ok_unit = quote!(::core::result::Result::<(), #facade::__internal::CommandError>::Ok(()));
    let tail = match (asynchronous, infallible) {
        (true, true) => quote!({ #call.await; #ok_unit }),
        (true, false) => quote!(#call.await),
        (false, true) => quote!({ #call; #ok_unit }),
        (false, false) => call,
    };
    let result = quote! {
        ::core::result::Result<(), #facade::__internal::CommandError>
    };
    if asynchronous {
        return Ok(quote_spanned! {handler.span()=>
            #[doc(hidden)]
            pub fn __invoke_async<'a>(
                #services: ::core::option::Option<&'a #facade::__internal::FrozenServices>,
                #cancellation: #facade::__internal::CancellationToken,
            ) -> ::core::pin::Pin<::std::boxed::Box<dyn ::core::future::Future<
                Output = #result,
            > + ::core::marker::Send + 'a>> {
                ::std::boxed::Box::pin(async move {
                    #(#assertions)*
                    #(#resolutions)*
                    #tail
                })
            }
        });
    }

    let sync_precheck = if roots.is_empty() {
        TokenStream::new()
    } else {
        quote! {
            #facade::__internal::validate_sync_handler(
                #services,
                #handler_name,
                &[#(#roots),*],
            )?;
        }
    };
    Ok(quote_spanned! {handler.span()=>
        #[doc(hidden)]
        pub fn __invoke_sync(
            #services: ::core::option::Option<&#facade::__internal::FrozenServices>,
            #cancellation: #facade::__internal::CancellationToken,
        ) -> #result {
            #(#assertions)*
            #sync_precheck
            #(#resolutions)*
            #tail
        }
    })
}
