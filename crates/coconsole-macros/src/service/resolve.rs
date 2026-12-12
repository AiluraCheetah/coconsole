//! Dependency resolution generation shared by service invokers, hook
//! adapters, and command adapters. Error channels stay caller-side:
//! service invokers match into typed/erased errors, while hook/command
//! adapters propagate with `?` through `resolve_binding`.

use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::{Ident, LitStr, Path, Type};

use super::deps::{DepKind, DepOwnership, is_dyn_trait};
use super::params::Dep;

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

/// The `.method(args).await` suffix resolving one dependency from a
/// registry expression. Async dispatch is by the binding's registered
/// resolver, never by the trait object's written bounds: supertrait-
/// inherited `Send + Sync` and plain `dyn Trait` under a sync
/// constructor both resolve correctly.
pub(crate) fn dependency_call(
    facade: &Path,
    dep_name: &LitStr,
    service_ty: &Type,
    kind: DepKind,
    ownership: DepOwnership,
    asynchronous: bool,
) -> TokenStream {
    let (base, trait_bound) = dependency_base(kind, ownership, is_dyn_trait(service_ty));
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
        quote!((#facade::__internal::ServiceIdentity::<#service_ty>::new(#dep_name)))
    };
    quote!(.#method #args #await_suffix)
}

/// One `let` binding resolving a dependency into `local`, propagating
/// failures with `?` (trait failures erased first). Required rejects a
/// missing registry; optional yields `None` without one.
#[allow(clippy::too_many_arguments)]
pub(crate) fn resolve_binding(
    facade: &Path,
    services: &Ident,
    found: &Ident,
    local: &Ident,
    dep_name: &LitStr,
    full_ty: &Type,
    kind: DepKind,
    service_ty: &Type,
    ownership: DepOwnership,
    asynchronous: bool,
) -> TokenStream {
    // Trait failures are erased first (not necessarily Send + Sync).
    let map_err = if is_dyn_trait(service_ty) {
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
    let call = dependency_call(facade, dep_name, service_ty, kind, ownership, asynchronous);
    match kind {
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
    }
}

/// The sync-handler precheck run before any service is constructed:
/// empty for async handlers and when nothing was injected.
pub(crate) fn sync_precheck(
    facade: &Path,
    services: &Ident,
    handler_name: &LitStr,
    roots: &[LitStr],
    asynchronous: bool,
) -> TokenStream {
    if asynchronous || roots.is_empty() {
        return TokenStream::new();
    }
    quote! {
        #facade::__internal::validate_sync_handler(
            #services,
            #handler_name,
            &[#(#roots),*],
        )?;
    }
}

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

#[cfg(test)]
mod tests {
    use super::dependency_base;
    use crate::service::deps::{DepKind, DepOwnership};

    #[test]
    fn dependency_base_table() {
        use DepKind::{Optional, Required};
        use DepOwnership::{Owned, Shared};

        // (kind, ownership, dyn trait, expected base, expected trait-generic flag)
        let cases = [
            (Required, Owned, false, "resolve_transient_erased", false),
            (Required, Owned, true, "resolve_transient_erased", false),
            (Required, Shared, false, "resolve_singleton_erased", false),
            (Required, Shared, true, "resolve_singleton_trait", true),
            (
                Optional,
                Owned,
                false,
                "resolve_optional_transient_erased",
                false,
            ),
            (
                Optional,
                Owned,
                true,
                "resolve_optional_transient_erased",
                false,
            ),
            (
                Optional,
                Shared,
                false,
                "resolve_optional_singleton_erased",
                false,
            ),
            (
                Optional,
                Shared,
                true,
                "resolve_optional_singleton_trait",
                true,
            ),
        ];
        for (kind, ownership, dyn_trait, base, trait_bound) in cases {
            assert_eq!(
                dependency_base(kind, ownership, dyn_trait),
                (base, trait_bound),
                "dyn_trait={dyn_trait}"
            );
        }
    }
}
