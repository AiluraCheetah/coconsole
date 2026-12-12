//! The erased hook adapter: dependency resolution and invocation.

use proc_macro2::TokenStream;
use quote::{quote, quote_spanned};
use syn::{Ident, LitStr, Path};

use super::analyze::HookParameter;
use crate::inputs;
use crate::service::{DepOwnership, dependency_kind, shared_assertion};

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
        resolutions.push(crate::service::resolve::resolve_binding(
            facade,
            &services,
            &found,
            &local,
            &dep_name,
            full_ty,
            kind,
            &service_ty,
            ownership,
            asynchronous,
        ));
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

    let sync_precheck = crate::service::resolve::sync_precheck(
        facade,
        &services,
        handler_name,
        &roots,
        asynchronous,
    );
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
