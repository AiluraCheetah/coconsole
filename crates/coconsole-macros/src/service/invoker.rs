//! Typed/erased invoker generation for one service constructor.

use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::{Ident, Path, Type};

use super::params::Dep;
use super::resolve::dep_resolves;
use super::result_type::result_success_type;
use crate::support::ungroup;

pub(super) fn constructor_body(
    name: &Ident,
    dep_arg_names: &[Ident],
    await_suffix: &TokenStream,
    output: &Type,
    facade: &Path,
) -> TokenStream {
    let call = quote!(#name(#(#dep_arg_names),*) #await_suffix);
    if result_success_type(output).is_some() {
        quote! {
            match #call {
                ::core::result::Result::Ok(value) => ::core::result::Result::Ok(value),
                ::core::result::Result::Err(error) => {
                    ::core::result::Result::Err(
                        #facade::__internal::TypedInvokeError::Constructor(error),
                    )
                }
            }
        }
    } else {
        quote!(::core::result::Result::Ok(#call))
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "generation-site parameter bundle stays explicit"
)]
pub(super) fn typed_wrapper(
    gates: &[TokenStream],
    wrapper: &Ident,
    registry: &Ident,
    facade: &Path,
    asynchronous: bool,
    service_identity_ty: &Type,
    error_ty: &Type,
    resolves: &[TokenStream],
    body: &TokenStream,
) -> TokenStream {
    let pin_ty = async_result_ty(
        &quote!(#service_identity_ty),
        &quote!(#facade::__internal::TypedInvokeError<#error_ty>),
    );
    let (return_ty, wrapped_body) = if asynchronous {
        (
            quote!(-> #pin_ty),
            quote! {
                ::std::boxed::Box::pin(async move {
                    #(#resolves)*
                    #body
                })
            },
        )
    } else {
        (
            quote! {
                -> ::core::result::Result<
                    #service_identity_ty,
                    #facade::__internal::TypedInvokeError<#error_ty>,
                >
            },
            quote! {
                #(#resolves)*
                #body
            },
        )
    };
    quote! {
        #(#gates)*
        #[doc(hidden)]
        #[allow(non_snake_case)]
        fn #wrapper(#registry: &#facade::FrozenServices) #return_ty {
            #wrapped_body
        }
    }
}

pub(super) fn erased_wrapper_name(name: &Ident) -> Ident {
    format_ident!(
        "__coconsole_service_erased_{}",
        name.to_string().trim_start_matches("r#"),
        span = name.span()
    )
}

pub(super) fn erased_invoker(
    wrapper: &Ident,
    call: TokenStream,
    dep_resolves: &[TokenStream],
    output: &Type,
    facade: &Path,
    gates: &[TokenStream],
    asynchronous: bool,
) -> TokenStream {
    let body = if result_success_type(output).is_some() {
        quote! {
            match #call {
                ::core::result::Result::Ok(value) => ::core::result::Result::Ok(
                    ::std::boxed::Box::new(value) as ::std::boxed::Box<dyn ::core::any::Any>,
                ),
                ::core::result::Result::Err(error) => ::core::result::Result::Err(
                    #facade::__internal::ErasedInvokeError::Constructor(
                        #facade::__internal::ErasedErrorValue(error).erase_error_payload(),
                    ),
                ),
            }
        }
    } else {
        quote! {
            ::core::result::Result::Ok(
                ::std::boxed::Box::new(#call) as ::std::boxed::Box<dyn ::core::any::Any>,
            )
        }
    };
    let registry = format_ident!("__coconsole_services", span = wrapper.span());
    let (return_ty, invocation) = if asynchronous {
        (
            async_result_ty(
                &quote!(::std::boxed::Box<dyn ::core::any::Any>),
                &quote!(#facade::__internal::ErasedInvokeError),
            ),
            quote! {
                ::std::boxed::Box::pin(async move {
                    #(#dep_resolves)*
                    #body
                })
            },
        )
    } else {
        (
            quote! {
                ::core::result::Result<
                    ::std::boxed::Box<dyn ::core::any::Any>,
                    #facade::__internal::ErasedInvokeError,
                >
            },
            quote! {
                #(#dep_resolves)*
                #body
            },
        )
    };
    quote! {
        #(#gates)*
        #[doc(hidden)]
        #[allow(non_snake_case, unused_variables)]
        fn #wrapper(
            #registry: &#facade::FrozenServices,
        ) -> #return_ty {
            use #facade::__internal::EraseErrorMessage as _;
            use #facade::__internal::EraseErrorPayload as _;
            #invocation
        }
    }
}

/// The boxed-future return shape shared by the async typed and erased
/// invokers; only the result payload and error types differ.
fn async_result_ty(output: &TokenStream, error: &TokenStream) -> TokenStream {
    quote! {
        ::core::pin::Pin<
            ::std::boxed::Box<dyn ::core::future::Future<
                Output = ::core::result::Result<#output, #error>,
            > + ::core::marker::Send + '_>,
        >
    }
}

/// Selects the invocation triple for this constructor's mode and
/// dependency shape, generating the typed wrapper and erased helpers.
#[expect(
    clippy::too_many_arguments,
    reason = "generation-site parameter bundle stays explicit"
)]
pub(super) fn select_invocation(
    asynchronous: bool,
    name: &Ident,
    deps: &[Dep],
    facade: &Path,
    gates: &[TokenStream],
    output: &Type,
    service_identity_ty: &Type,
    error_ty: &Type,
    wrapper: &Ident,
    erased_wrapper: &Ident,
    registry: &Ident,
    await_suffix: &TokenStream,
) -> (TokenStream, TokenStream, TokenStream, TokenStream) {
    let dep_arg_names: Vec<Ident> = deps.iter().map(|dep| dep.arg_name.clone()).collect();
    let dep_types: Vec<Type> = deps.iter().map(|dep| dep.full_ty.clone()).collect();
    if asynchronous {
        let typed = typed_wrapper(
            gates,
            wrapper,
            registry,
            facade,
            asynchronous,
            service_identity_ty,
            error_ty,
            &dep_resolves(deps, facade, registry, false, asynchronous),
            &constructor_body(name, &dep_arg_names, await_suffix, output, facade),
        );
        let call = quote!(#name(#(#dep_arg_names),*) #await_suffix);
        let erased = erased_invoker(
            erased_wrapper,
            call,
            &dep_resolves(deps, facade, registry, true, asynchronous),
            output,
            facade,
            gates,
            true,
        );
        let ty = quote!(
            #facade::__internal::TypedAsyncServiceInvoker<#service_identity_ty, #error_ty>
        );
        let value = quote!(#facade::__internal::TypedAsyncServiceInvoker(#wrapper));
        let erased_attach = quote! {
            .with_erased_async_invoker(#erased_wrapper as #facade::__internal::ErasedAsyncServiceInvoker)
        };
        (ty, value, quote!(#typed #erased), erased_attach)
    } else if deps.is_empty() {
        let arg_tys = &dep_types;
        let ty = quote!(fn(#(#arg_tys),*) -> #output);
        let value = quote!(#name as fn(#(#arg_tys),*) -> #output);
        let call = quote!(#name() #await_suffix);
        let helper = erased_invoker(erased_wrapper, call, &[], output, facade, gates, false);
        let erased_attach = quote! {
            .with_erased_invoker(#erased_wrapper as #facade::__internal::ErasedServiceInvoker)
        };
        (ty, value, helper, erased_attach)
    } else {
        let typed = typed_wrapper(
            gates,
            wrapper,
            registry,
            facade,
            asynchronous,
            service_identity_ty,
            error_ty,
            &dep_resolves(deps, facade, registry, false, asynchronous),
            &constructor_body(name, &dep_arg_names, await_suffix, output, facade),
        );
        let call = quote!(#name(#(#dep_arg_names),*) #await_suffix);
        let erased = erased_invoker(
            erased_wrapper,
            call.clone(),
            &dep_resolves(deps, facade, registry, true, asynchronous),
            output,
            facade,
            gates,
            false,
        );
        let ty = quote!(
            #facade::__internal::TypedServiceInvoker<#service_identity_ty, #error_ty>
        );
        let value = quote!(
            #facade::__internal::TypedServiceInvoker(
                #wrapper as fn(&#facade::FrozenServices) -> ::core::result::Result<
                    #service_identity_ty,
                    #facade::__internal::TypedInvokeError<#error_ty>,
                >
            )
        );
        // The async erased wrapper is skipped when a dep mentions Rc:
        // holding it across an await would make the future !Send. Other
        // non-Send dep types are this heuristic's documented boundary; the
        // sync path is unchanged.
        let attach_async = !any_type_mentions_rc(&dep_types);
        let erased_async_wrapper = format_ident!(
            "__coconsole_service_erased_async_{}",
            name.to_string().trim_start_matches("r#"),
            span = erased_wrapper.span()
        );
        let erased_async = if attach_async {
            erased_invoker(
                &erased_async_wrapper,
                call.clone(),
                &dep_resolves(deps, facade, registry, true, true),
                output,
                facade,
                gates,
                true,
            )
        } else {
            TokenStream::new()
        };
        let erased_async_attach = if attach_async {
            quote! {
                .with_erased_async_invoker(#erased_async_wrapper as #facade::__internal::ErasedAsyncServiceInvoker)
            }
        } else {
            TokenStream::new()
        };
        let erased_attach = quote! {
            .with_erased_invoker(#erased_wrapper as #facade::__internal::ErasedServiceInvoker)
            #erased_async_attach
        };
        (
            ty,
            value,
            quote!(#typed #erased #erased_async),
            erased_attach,
        )
    }
}

/// Returns whether any of `tys` mentions `Rc` as a path segment or generic
/// argument. The conservative `Send` heuristic for generated async wrappers
/// treats an `Rc` dependency held across an await as making the wrapper
/// future `!Send`.
pub(super) fn any_type_mentions_rc(tys: &[Type]) -> bool {
    tys.iter().any(type_mentions_rc)
}

fn type_mentions_rc(ty: &Type) -> bool {
    match ungroup(ty) {
        Type::Path(path) => path_mentions_rc(&path.path),
        Type::Reference(r) => type_mentions_rc(&r.elem),
        Type::Ptr(p) => type_mentions_rc(&p.elem),
        Type::Slice(s) => type_mentions_rc(&s.elem),
        Type::Array(a) => type_mentions_rc(&a.elem),
        Type::Tuple(t) => t.elems.iter().any(type_mentions_rc),
        Type::TraitObject(o) => o.bounds.iter().any(|bound| match bound {
            syn::TypeParamBound::Trait(b) => path_mentions_rc(&b.path),
            _ => false,
        }),
        _ => false,
    }
}

fn path_mentions_rc(path: &Path) -> bool {
    path.segments.iter().any(|seg| seg.ident == "Rc")
        || path.segments.iter().any(|seg| match &seg.arguments {
            syn::PathArguments::AngleBracketed(args) => args.args.iter().any(
                |arg| matches!(arg, syn::GenericArgument::Type(inner) if type_mentions_rc(inner)),
            ),
            _ => false,
        })
}

#[cfg(test)]
mod tests {
    use syn::Type;

    use super::any_type_mentions_rc;

    #[test]
    fn any_type_mentions_rc_reaches_every_type_position() {
        for source in [
            "Rc<u32>",
            "std::rc::Rc<u32>",
            "Vec<Rc<u32>>",
            "&Rc<u32>",
            "*const Rc<u32>",
            "[Rc<u32>]",
            "[Rc<u32>; 3]",
            "(u32, Rc<u32>)",
            "dyn Rc",
        ] {
            let ty: Type = syn::parse_str(source).expect("fixture type");
            assert!(any_type_mentions_rc(&[ty]), "{source}");
        }
        for source in ["u32", "Vec<u8>", "Box<u32>", "&u32"] {
            let ty: Type = syn::parse_str(source).expect("fixture type");
            assert!(!any_type_mentions_rc(&[ty]), "{source}");
        }
        assert!(!any_type_mentions_rc(&[]));
    }
}
