//! Expand a transient service constructor into a callable function and descriptor.

use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::{
    FnArg, Ident, ItemFn, Meta, Pat, Result, ReturnType, Token, Type,
    parse::{Parse, ParseStream},
    punctuated::Punctuated,
};

use crate::support;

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

    if let syn::Safety::Unsafe(unsafety) = &sig.safety {
        return Err(support::unsupported(
            unsafety,
            "service constructors cannot be unsafe",
        ));
    }
    if !sig.generics.params.is_empty() {
        return Err(support::unsupported(
            &sig.generics,
            "service constructors cannot declare generic parameters",
        ));
    }
    if let Some(clause) = &sig.generics.where_clause {
        return Err(support::unsupported(
            clause,
            "service constructors cannot have a where clause",
        ));
    }
    if let Some(variadic) = &sig.variadic {
        return Err(support::unsupported(
            variadic,
            "service constructors cannot be variadic",
        ));
    }
    if let Some(abi) = &sig.abi {
        return Err(support::unsupported(
            abi,
            "service constructors cannot declare an explicit ABI",
        ));
    }

    let mut deps = Vec::new();
    let mut dep_types = Vec::new();
    let mut dep_arg_names = Vec::new();
    for input in &sig.inputs {
        let FnArg::Typed(input) = input else {
            return Err(support::unsupported(
                input,
                "service constructors cannot take a self receiver",
            ));
        };
        let Pat::Ident(binding) = input.pat.as_ref() else {
            return Err(support::unsupported(
                &input.pat,
                "use a named service dependency without destructuring",
            ));
        };
        if binding.by_ref.is_some() || binding.subpat.is_some() {
            return Err(support::unsupported(
                &input.pat,
                "use a plain or mutable dependency name",
            ));
        }
        if let Some(marker) = input.attrs.iter().find(|attr| is_input_marker(attr.path())) {
            return Err(support::unsupported(
                marker,
                "service constructors do not accept command input markers; declare only service dependencies",
            ));
        }
        if let Some(attr) = input
            .attrs
            .iter()
            .find(|attr| attr.path().is_ident("cfg") || attr.path().is_ident("cfg_attr"))
        {
            return Err(support::unsupported(
                attr,
                "conditional service dependency parameters are not supported",
            ));
        }

        require_explicit_type(&input.ty)?;
        if matches!(ungroup(&input.ty), Type::Reference(_)) {
            return Err(support::unsupported(
                &input.ty,
                "borrowed service dependencies are unsupported; use an owned dependency type",
            ));
        }

        let raw = binding.ident.to_string();
        let declared = raw.strip_prefix("r#").unwrap_or(&raw);
        let (kind, service_ty, ownership) = dependency_kind(&input.ty)?;
        deps.push(Dep {
            name: syn::LitStr::new(declared, binding.ident.span()),
            service_ty,
            kind,
            ownership,
            full_ty: (*input.ty).clone(),
        });
        dep_types.push((*input.ty).clone());
        dep_arg_names.push(binding.ident.clone());
    }

    let output = match &sig.output {
        ReturnType::Default => syn::parse_quote!(()),
        ReturnType::Type(_, ty) => {
            require_explicit_type(ty)?;
            (**ty).clone()
        }
    };
    let service_identity_ty = result_success_type(&output).unwrap_or_else(|| output.clone());

    let facade = support::facade_path(name.span())?;
    let raw = name.to_string();
    let declared = raw.strip_prefix("r#").unwrap_or(&raw);
    let service_name = syn::LitStr::new(declared, name.span());
    let gates = conditional_attrs(&function.attrs)?;

    let dep_entries = deps.iter().map(|dep| {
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
    });

    // Compiler-checked assertions for shared dependencies: every spelling that
    // we classify as Shared must actually be `::std::sync::Arc<Inner>` (or an
    // `Option` of it).  A shadowed or local `Arc` therefore fails to compile
    // instead of being silently recorded as Shared.
    let dep_assertions: Vec<TokenStream> = deps
        .iter()
        .filter(|dep| dep.ownership == DepOwnership::Shared)
        .map(|dep| {
            let full_ty = &dep.full_ty;
            let inner = &dep.service_ty;
            let target = match dep.kind {
                DepKind::Optional => {
                    quote!(::core::option::Option<::std::sync::Arc<#inner>>)
                }
                DepKind::Required => quote!(::std::sync::Arc<#inner>),
            };
            quote! {
                const _: () = {
                    let _ = |value: #full_ty| -> #target { value };
                };
            }
        })
        .collect();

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

    let (invocation_ty, invocation_value, helper) = if sig.asyncness.is_some() {
        let future_ty: Type = syn::parse_quote!(
            ::core::pin::Pin<::std::boxed::Box<dyn ::core::future::Future<Output = #output>>>
        );
        let arg_tys = &dep_types;
        let arg_names = &dep_arg_names;
        let wrapper = format_ident!(
            "__coconsole_service_invoke_{}",
            name.to_string().trim_start_matches("r#"),
            span = name.span()
        );
        let ty = quote!(fn(#(#arg_tys),*) -> #future_ty);
        let value = quote!(#wrapper as fn(#(#arg_tys),*) -> #future_ty);
        let helper = quote! {
            #(#gates)*
            #[doc(hidden)]
            #[allow(non_snake_case)]
            #vis fn #wrapper(#(#arg_names: #arg_tys),*) -> #future_ty {
                ::std::boxed::Box::pin(#name(#(#arg_names),*))
            }
        };
        (ty, value, helper)
    } else {
        let arg_tys = &dep_types;
        let ty = quote!(fn(#(#arg_tys),*) -> #output);
        let value = quote!(#name as fn(#(#arg_tys),*) -> #output);
        (ty, value, TokenStream::new())
    };

    let bind = if bindings.is_empty() {
        TokenStream::new()
    } else {
        let entries = bindings.iter().map(|binding| {
            let raw = binding.name.to_string();
            let name = syn::LitStr::new(raw.trim_start_matches("r#"), binding.name.span());
            let object = &binding.object;
            quote! {
                #facade::__internal::generated_binding(#name, #service_name, ::std::any::TypeId::of::<#object>(), || {
                    #facade::__internal::erase_binding::<#object>(|services| {
                        let original = #facade::__internal::resolve_binding_target::<#service_identity_ty, #invocation_ty>(
                            services,
                            #facade::__internal::ServiceIdentity::new(#service_name),
                        )?;
                        let shared: ::std::sync::Arc<#object> = original;
                        ::core::result::Result::Ok(shared)
                    })
                })
            }
        });
        quote!(.with_generated_bindings(&[#(#entries),*]))
    };

    // Keep the original constructor callable.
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
            ) #bind;

        #(#gates)*
        #vis mod #name_mod {
            /// The generated service descriptor.
            #inner_vis use super::#hidden as SERVICE;
        }
    })
}

struct Binding {
    name: Ident,
    object: Type,
}

impl Parse for Binding {
    fn parse(input: ParseStream<'_>) -> Result<Self> {
        let name = input.parse()?;
        input.parse::<Token![=]>()?;
        let object = input.parse()?;
        if !matches!(&object, Type::TraitObject(object) if object.dyn_token.is_some()) {
            return Err(support::unsupported(
                &object,
                "binding target must be a dyn trait type",
            ));
        }
        Ok(Self { name, object })
    }
}

fn parse_bindings(args: TokenStream, function: &ItemFn, attribute: &str) -> Result<Vec<Binding>> {
    if args.is_empty() {
        return Ok(Vec::new());
    }
    if attribute != "singleton" {
        return Err(support::unsupported(
            &function.sig.ident,
            &format!("#[{attribute}] does not accept options"),
        ));
    }
    let options = support::parse_options(args)?;
    let Some(Meta::List(bind)) = options.first() else {
        return Err(support::unsupported(
            &function.sig.ident,
            "use #[singleton(bind(key = dyn Trait))]",
        ));
    };
    if options.len() != 1 || !bind.path.is_ident("bind") {
        return Err(support::unsupported(
            bind,
            "use #[singleton(bind(key = dyn Trait))]",
        ));
    }
    if function.sig.asyncness.is_some() || !function.sig.inputs.is_empty() {
        return Err(support::unsupported(
            bind,
            "trait bindings currently require a synchronous singleton with no constructor parameters",
        ));
    }
    let bindings =
        bind.parse_args_with(Punctuated::<Binding, Token![,]>::parse_separated_nonempty)?;
    Ok(bindings.into_iter().collect())
}

struct Dep {
    name: syn::LitStr,
    service_ty: Type,
    kind: DepKind,
    ownership: DepOwnership,
    full_ty: Type,
}

enum DepKind {
    Required,
    Optional,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DepOwnership {
    Owned,
    Shared,
}

fn dependency_kind(ty: &Type) -> Result<(DepKind, Type, DepOwnership)> {
    let (kind, inner) = if let Some(option_inner) = option_inner(ty) {
        (DepKind::Optional, option_inner.clone())
    } else {
        (DepKind::Required, ty.clone())
    };
    match arc_inner(&inner) {
        ArcClassification::Shared(arc_inner) => Ok((kind, arc_inner.clone(), DepOwnership::Shared)),
        ArcClassification::NotArc => Ok((kind, inner, DepOwnership::Owned)),
        ArcClassification::Unsupported(span) => Err(support::unsupported(
            span,
            "shared dependencies must use std::sync::Arc, alloc::sync::Arc, sync::Arc, or Arc (an alias of std::sync::Arc); other spellings are unsupported",
        )),
    }
}

enum ArcClassification<'a> {
    Shared(&'a Type),
    NotArc,
    Unsupported(&'a syn::Ident),
}

fn arc_inner(ty: &Type) -> ArcClassification<'_> {
    let Type::Path(path) = ungroup(ty) else {
        return ArcClassification::NotArc;
    };
    if path.qself.is_some() {
        return ArcClassification::NotArc;
    }
    let segment = match path.path.segments.last() {
        Some(segment) => segment,
        None => return ArcClassification::NotArc,
    };
    if segment.ident != "Arc" {
        return ArcClassification::NotArc;
    }
    let syn::PathArguments::AngleBracketed(args) = &segment.arguments else {
        return ArcClassification::NotArc;
    };
    if args.args.len() != 1 {
        return ArcClassification::NotArc;
    }
    let inner = match args.args.first() {
        Some(syn::GenericArgument::Type(inner)) => inner,
        _ => return ArcClassification::NotArc,
    };
    let segments = &path.path.segments;
    let fully_qualified = segments.len() == 3
        && (segments[0].ident == "std" || segments[0].ident == "alloc")
        && segments[1].ident == "sync"
        && segments[2].ident == "Arc";
    // Genuine standard paths are trusted.
    if fully_qualified {
        return ArcClassification::Shared(inner);
    }
    // `sync::Arc` resolves to std::sync::Arc when `use std::sync;` is in
    // scope; `Arc` resolves when `use std::sync::Arc;` is in scope.  Both are
    // classified as shared and verified at compile time by the generated
    // assertion below, so a shadowed or local Arc is diagnosed instead of
    // silently marked Shared.
    let shorthand =
        (segments.len() == 2 && segments[0].ident == "sync" && segments[1].ident == "Arc")
            || (segments.len() == 1 && segments[0].ident == "Arc");
    if shorthand {
        return ArcClassification::Shared(inner);
    }
    ArcClassification::Unsupported(&segment.ident)
}

fn option_inner(ty: &Type) -> Option<&Type> {
    let Type::Path(path) = ungroup(ty) else {
        return None;
    };
    if path.qself.is_some() {
        return None;
    }
    let segment = path.path.segments.last()?;
    if segment.ident != "Option" {
        return None;
    }
    let syn::PathArguments::AngleBracketed(args) = &segment.arguments else {
        return None;
    };
    if args.args.len() != 1 {
        return None;
    }
    let syn::GenericArgument::Type(inner) = args.args.first()? else {
        return None;
    };
    // Accept Option<T>, std::option::Option<T>, core::option::Option<T>.
    let segments = &path.path.segments;
    let is_option = segments.len() == 1
        || (segments.len() == 3
            && (segments[0].ident == "std" || segments[0].ident == "core")
            && segments[1].ident == "option"
            && segments[2].ident == "Option");
    is_option.then_some(inner)
}

/// Extracts `T` from `Result<T, E>` (or std/core qualified) for service identity.
///
/// A fallible constructor returns `Result<T, E>` but the service identity is
/// the successful output `T`; resolution propagates the constructor error.
fn result_success_type(ty: &Type) -> Option<Type> {
    let Type::Path(path) = ungroup(ty) else {
        return None;
    };
    if path.qself.is_some() {
        return None;
    }
    let segment = path.path.segments.last()?;
    if segment.ident != "Result" {
        return None;
    }
    let syn::PathArguments::AngleBracketed(args) = &segment.arguments else {
        return None;
    };
    let mut iter = args.args.iter();
    let ok = match iter.next()? {
        syn::GenericArgument::Type(ty) => ty.clone(),
        _ => return None,
    };
    // Require an explicit error type argument.
    match iter.next()? {
        syn::GenericArgument::Type(_) => {}
        _ => return None,
    }
    if iter.next().is_some() {
        return None;
    }
    let segments = &path.path.segments;
    let is_result = segments.len() == 1
        || (segments.len() == 3
            && (segments[0].ident == "std" || segments[0].ident == "core")
            && segments[1].ident == "result"
            && segments[2].ident == "Result");
    is_result.then_some(ok)
}

fn is_input_marker(path: &syn::Path) -> bool {
    path.is_ident("arg")
        || path.is_ident("flag")
        || path.is_ident("args")
        || path.is_ident("globals")
}

fn require_explicit_type(ty: &Type) -> Result<()> {
    match ungroup(ty) {
        Type::ImplTrait(_) | Type::Infer(_) | Type::Macro(_) | Type::Verbatim(_) => {
            return Err(support::unsupported(
                ty,
                "service constructors need an explicit type; opaque, inferred and macro types are unsupported",
            ));
        }
        Type::Array(t) => require_explicit_type(&t.elem)?,
        Type::FnPtr(t) => {
            for input in &t.inputs {
                require_explicit_type(&input.ty)?;
            }
            if let ReturnType::Type(_, ret) = &t.output {
                require_explicit_type(ret)?;
            }
        }
        Type::Paren(t) => require_explicit_type(&t.elem)?,
        Type::Path(t) => {
            if let Some(qself) = &t.qself {
                require_explicit_type(&qself.ty)?;
            }
            for segment in &t.path.segments {
                match &segment.arguments {
                    syn::PathArguments::None => {}
                    syn::PathArguments::AngleBracketed(args) => {
                        for arg in &args.args {
                            if let syn::GenericArgument::Type(inner) = arg {
                                require_explicit_type(inner)?;
                            }
                        }
                    }
                    syn::PathArguments::Parenthesized(args) => {
                        for input in &args.inputs {
                            require_explicit_type(&input.ty)?;
                        }
                        if let ReturnType::Type(_, ret) = &args.output {
                            require_explicit_type(ret)?;
                        }
                    }
                }
            }
        }
        Type::Ptr(t) => require_explicit_type(&t.elem)?,
        Type::Reference(t) => require_explicit_type(&t.elem)?,
        Type::Slice(t) => require_explicit_type(&t.elem)?,
        Type::Tuple(t) => {
            for elem in &t.elems {
                require_explicit_type(elem)?;
            }
        }
        Type::TraitObject(t) => {
            for bound in &t.bounds {
                if let syn::TypeParamBound::Trait(bound) = bound {
                    for segment in &bound.path.segments {
                        if let syn::PathArguments::AngleBracketed(args) = &segment.arguments {
                            for arg in &args.args {
                                if let syn::GenericArgument::Type(inner) = arg {
                                    require_explicit_type(inner)?;
                                }
                            }
                        }
                    }
                }
            }
        }
        _ => {}
    }
    Ok(())
}

fn ungroup(mut ty: &Type) -> &Type {
    loop {
        ty = match ty {
            Type::Paren(value) => &value.elem,
            Type::Group(value) => &value.elem,
            _ => return ty,
        };
    }
}

fn conditional_attrs(attrs: &[syn::Attribute]) -> Result<Vec<TokenStream>> {
    attrs
        .iter()
        .filter_map(|attr| conditional_meta(&attr.meta).transpose())
        .map(|meta| meta.map(|meta| quote!(#[#meta])))
        .collect()
}

fn conditional_meta(meta: &syn::Meta) -> Result<Option<TokenStream>> {
    if meta.path().is_ident("cfg") {
        return Ok(Some(quote!(#meta)));
    }
    let syn::Meta::List(list) = meta else {
        return Ok(None);
    };
    if !list.path.is_ident("cfg_attr") {
        return Ok(None);
    }
    let items = support::parse_options(list.tokens.clone())?;
    let mut items = items.iter();
    let Some(condition) = items.next() else {
        return Ok(None);
    };
    let nested: Vec<_> = items
        .filter_map(|item| conditional_meta(item).transpose())
        .collect::<Result<_>>()?;
    Ok((!nested.is_empty()).then(|| quote!(cfg_attr(#condition, #(#nested),*))))
}

fn strip_markers(function: &mut ItemFn) {
    for argument in &mut function.sig.inputs {
        if let FnArg::Typed(argument) = argument {
            argument.attrs.retain(|attr| !is_input_marker(attr.path()));
        }
    }
}
