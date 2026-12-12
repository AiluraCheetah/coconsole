//! Service-invoker dependency resolution generation: typed/erased
//! error matching around the shared resolver calls in
//! `crate::dependency`. Invokers return typed/erased errors instead of
//! propagating with `?`.

use proc_macro2::TokenStream;
use quote::quote;
use syn::{Ident, Path};

use super::deps::is_dyn_trait;
use super::params::Dep;
use crate::dependency::dependency_call;

pub(super) fn resolve_call(
    dep: &Dep,
    async_mode: bool,
    facade: &Path,
    registry: &Ident,
) -> TokenStream {
    let suffix = dependency_call(
        facade,
        &dep.name,
        &dep.service_ty,
        dep.kind,
        dep.ownership,
        async_mode,
    );
    quote!(#registry #suffix)
}

pub(super) fn carried_of(dep: &Dep, facade: &Path) -> TokenStream {
    if is_dyn_trait(&dep.service_ty) {
        quote!(#facade::__internal::erase_trait_resolution_error(error))
    } else {
        quote!(error)
    }
}

pub(super) fn dep_resolves(
    deps: &[Dep],
    dep_arg_names: &[Ident],
    facade: &Path,
    registry: &Ident,
    erased: bool,
    async_mode: bool,
) -> Vec<TokenStream> {
    deps.iter()
        .zip(dep_arg_names.iter())
        .map(|(dep, arg_name)| {
            let call = resolve_call(dep, async_mode, facade, registry);
            let carried = carried_of(dep, facade);
            let dep_name = &dep.name;
            let dependency_error = if erased {
                quote! {
                    #facade::__internal::ErasedInvokeError::Dependency(
                        #facade::__internal::erase_dependency_error(#dep_name, #carried),
                    )
                }
            } else {
                quote! {
                    #facade::__internal::TypedInvokeError::Dependency(#dep_name, #carried)
                }
            };
            quote! {
                let #arg_name = match #call {
                    ::core::result::Result::Ok(value) => value,
                    ::core::result::Result::Err(error) => {
                        return ::core::result::Result::Err(#dependency_error);
                    }
                };
            }
        })
        .collect()
}
