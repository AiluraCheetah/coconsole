//! Descriptor dependency entries and shared-`Arc` assertions.

use proc_macro2::TokenStream;
use quote::quote;
use syn::Path;

use super::deps::{DepKind, DepOwnership, shared_assertion};
use super::params::Dep;

/// One `DependencyRequest` entry per declared dependency.
pub(super) fn dep_entries(deps: &[Dep], facade: &Path) -> Vec<TokenStream> {
    deps.iter()
        .map(|dep| {
            let dep_name = &dep.name;
            let service_ty = &dep.service_ty;
            let ctor = match dep.kind {
                DepKind::Required => quote!(required_typed),
                DepKind::Optional => quote!(optional_typed),
            };
            let ownership = match dep.ownership {
                DepOwnership::Owned => quote!(#facade::__internal::DependencyOwnership::Owned),
                DepOwnership::Shared => quote!(#facade::__internal::DependencyOwnership::Shared),
            };
            quote! {
                #facade::__internal::DependencyRequest::#ctor(
                    #facade::__internal::ServiceIdentity::<#service_ty>::new(#dep_name).as_ref(),
                    ::core::any::TypeId::of::<#service_ty>(),
                    #ownership,
                )
            }
        })
        .collect()
}

/// Compile-time assertions for every shared (`Arc`) dependency.
pub(super) fn dep_assertions(deps: &[Dep]) -> Vec<TokenStream> {
    deps.iter()
        .filter(|dep| dep.ownership == DepOwnership::Shared)
        .map(|dep| shared_assertion(&dep.full_ty, dep.kind, &dep.service_ty))
        .collect()
}
