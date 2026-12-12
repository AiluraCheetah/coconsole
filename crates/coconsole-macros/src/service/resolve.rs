//! Dependency resolution calls shared by the typed/erased invokers.

use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::{Ident, Path};

use super::deps::is_dyn_trait;
use super::params::Dep;

pub(super) fn resolve_call(
    dep: &Dep,
    async_mode: bool,
    facade: &Path,
    registry: &Ident,
) -> TokenStream {
    let dep_name = &dep.name;
    let service_ty = &dep.service_ty;
    let identity = quote! {
        #facade::__internal::ServiceIdentity::<#service_ty>::new(#dep_name)
    };
    let base = crate::inputs::dependency_base(dep.kind, dep.ownership, is_dyn_trait(service_ty)).0;
    // Same runtime dispatch rule as command handlers: an async
    // invoker always calls the async trait API and the container
    // selects the registered resolver.
    let use_async = async_mode;
    let method = if use_async {
        format_ident!("{base}_async")
    } else {
        format_ident!("{base}")
    };
    let await_suffix = if use_async {
        quote!(.await)
    } else {
        TokenStream::new()
    };
    if is_dyn_trait(service_ty) {
        quote!(#registry.#method::<#service_ty>(#dep_name) #await_suffix)
    } else {
        quote!(#registry.#method(#identity) #await_suffix)
    }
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
