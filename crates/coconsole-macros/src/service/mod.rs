//! Expands a service constructor (transient or singleton) into a callable
//! function and descriptor.

use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::{ItemFn, Result, ReturnType};

use crate::support;
use crate::type_check::require_explicit_type;

mod bindings;
pub(crate) mod deps;
mod descriptor;
mod invoker;
mod params;
pub(crate) mod resolve;
mod result_type;

pub(crate) use deps::{DepOwnership, dependency_kind, shared_assertion};

use bindings::{bind_entries, parse_bindings};
use descriptor::{dep_assertions, dep_entries};
use invoker::{erased_wrapper_name, select_invocation};
use params::{collect_deps, strip_markers};
use result_type::{result_error_type, result_success_type};

/// Expands a `#[service]`/`#[singleton]` constructor into the preserved fn, invoker wrappers, and generated descriptor (plus trait bindings for `#[singleton(bind(...))]`).
pub(crate) fn expand(
    args: TokenStream,
    mut function: ItemFn,
    lifetime: TokenStream,
    attribute: &str,
) -> Result<TokenStream> {
    let bindings = parse_bindings(args, &function, attribute)?;

    if let Some(activation) = function.attrs.iter().find(|attr| {
        attr.path()
            .segments
            .last()
            .is_some_and(|segment| segment.ident == "service" || segment.ident == "singleton")
    }) {
        return Err(support::unsupported(
            activation,
            "service constructors may have only one #[service] or #[singleton] activation",
        ));
    }

    let name = function.sig.ident.clone();
    let vis = function.vis.clone();
    let sig = &function.sig;

    crate::signature::validate_head(
        sig,
        &crate::signature::HeadRules {
            owner: "service constructors",
            variadic_first: false,
            check_const: false,
            abi: crate::signature::AbiCheck::AfterVariadic,
        },
    )?;

    let (deps, dep_types, dep_arg_names) = collect_deps(sig)?;

    let output = match &sig.output {
        ReturnType::Default => syn::parse_quote!(()),
        ReturnType::Type(_, ty) => {
            require_explicit_type(
                ty,
                "service constructors need an explicit type; opaque, inferred and macro types are unsupported",
            )?;
            (**ty).clone()
        }
    };
    let service_identity_ty = result_success_type(&output).unwrap_or_else(|| output.clone());

    let facade = support::facade_path(name.span())?;
    let service_name = support::declared_name(&name);
    let gates = support::conditional_attrs(&function.attrs)?;

    let dep_entries = dep_entries(&deps, &facade);
    let dep_assertions = dep_assertions(&deps);

    let mode = if sig.asyncness.is_some() {
        quote!(#facade::__internal::ConstructorMode::Async)
    } else {
        quote!(#facade::__internal::ConstructorMode::Sync)
    };

    let hidden = format_ident!(
        "__COCONSOLE_SERVICE_DESCRIPTOR_{}",
        name.to_string().trim_start_matches("r#"),
        span = name.span()
    );

    let asynchronous = sig.asyncness.is_some();
    let error_ty = result_error_type(&output)
        .unwrap_or_else(|| syn::parse_quote!(::core::convert::Infallible));
    let wrapper = format_ident!(
        "__coconsole_service_invoke_{}",
        name.to_string().trim_start_matches("r#"),
        span = name.span()
    );
    let erased_wrapper = erased_wrapper_name(&name);
    let registry = format_ident!("__coconsole_services", span = name.span());
    let await_suffix = if asynchronous {
        quote!(.await)
    } else {
        TokenStream::new()
    };

    let (invocation_ty, invocation_value, helper, erased_attach) = select_invocation(
        asynchronous,
        &name,
        &dep_arg_names,
        &dep_types,
        &deps,
        &facade,
        &gates,
        &output,
        &service_identity_ty,
        &error_ty,
        &wrapper,
        &erased_wrapper,
        &registry,
        &await_suffix,
    );

    let bind = bind_entries(
        &bindings,
        &facade,
        &service_identity_ty,
        &invocation_ty,
        &service_name,
        &mode,
        asynchronous,
    );

    strip_markers(&mut function);
    let original = function;
    let name_mod = name.clone();
    let inner_vis: TokenStream = match &vis {
        syn::Visibility::Inherited => quote!(pub(super)),
        other => quote!(#other),
    };

    Ok(quote! {
        #original

        #helper

        #(#dep_assertions)*

        #(#gates)*
        #[doc(hidden)]
        #[allow(non_upper_case_globals)]
        #vis const #hidden: #facade::__internal::ServiceDescriptor<#service_identity_ty, #invocation_ty> =
            #facade::__internal::ServiceDescriptor::generated(
                #facade::__internal::ServiceIdentity::<#service_identity_ty>::new(#service_name),
                #facade::__internal::ServiceLifetime::#lifetime,
                #mode,
                &[#(#dep_entries),*],
                #invocation_value,
            ) #bind #erased_attach;

        #(#gates)*
        #vis mod #name_mod {
            /// The generated service descriptor.
            #inner_vis use super::#hidden as SERVICE;
        }
    })
}
