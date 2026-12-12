//! Hook signature analysis: parameter classification and return shape.

use syn::{FnArg, GenericArgument, Ident, Pat, Path, PathArguments, ReturnType, Type};

use crate::support;

/// One analyzed hook parameter: an owned dependency parameter, or the
/// single `#[cancellation]` token parameter.
pub(super) struct HookParameter {
    pub(super) name: Ident,
    pub(super) ty: Type,
    pub(super) cancellation: bool,
}

pub(super) type HookAnalysis = (Vec<HookParameter>, Type, bool);

pub(super) fn activates_hook(path: &Path) -> bool {
    path.segments.last().is_some_and(|segment| {
        segment.ident == "before"
            || segment.ident == "after"
            || segment.ident == "finally"
            || segment.ident == "command"
    })
}

pub(super) fn analyze(sig: &syn::Signature, facade: &Path) -> syn::Result<HookAnalysis> {
    // Variadic is checked first: a C-variadic hook must also be unsafe and
    // extern "C", so the safety/ABI diagnostics would otherwise shadow it.
    if let Some(variadic) = &sig.variadic {
        return Err(support::unsupported(
            variadic,
            "lifecycle hooks cannot be variadic",
        ));
    }
    if let syn::Safety::Unsafe(unsafety) = &sig.safety {
        return Err(support::unsupported(
            unsafety,
            "lifecycle hooks cannot be unsafe",
        ));
    }
    if let Some(constness) = &sig.constness {
        return Err(support::unsupported(
            constness,
            "lifecycle hooks cannot be const functions",
        ));
    }
    if let Some(abi) = &sig.abi {
        return Err(support::unsupported(
            abi,
            "lifecycle hooks cannot declare an explicit ABI",
        ));
    }
    if !sig.generics.params.is_empty() {
        return Err(support::unsupported(
            &sig.generics,
            "lifecycle hooks cannot declare generic parameters",
        ));
    }
    if let Some(clause) = &sig.generics.where_clause {
        return Err(support::unsupported(
            clause,
            "lifecycle hooks cannot have a where clause",
        ));
    }
    let mut params = Vec::new();
    let mut cancellation_seen = false;
    for input in &sig.inputs {
        let FnArg::Typed(input) = input else {
            return Err(support::unsupported(
                input,
                "lifecycle hooks cannot take a self receiver",
            ));
        };
        let Pat::Ident(binding) = input.pat.as_ref() else {
            return Err(support::unsupported(
                &input.pat,
                "use a named hook parameter without destructuring",
            ));
        };
        if binding.by_ref.is_some() || binding.subpat.is_some() {
            return Err(support::unsupported(
                &input.pat,
                "use a plain or mutable hook parameter name",
            ));
        }
        let mut is_cancellation = false;
        if let Some(marker) = input
            .attrs
            .iter()
            .find(|attr| attr.path().is_ident("cancellation"))
        {
            if !matches!(marker.meta, syn::Meta::Path(_)) {
                return Err(support::unsupported(
                    marker,
                    "use bare #[cancellation] for the invocation cancellation token",
                ));
            }
            if cancellation_seen {
                return Err(support::unsupported(
                    marker,
                    "declare only one #[cancellation] parameter",
                ));
            }
            if !crate::signature::is_cancellation_token_type(&input.ty) {
                return Err(support::unsupported(
                    &input.ty,
                    "the #[cancellation] hook parameter must be a CancellationToken",
                ));
            }
            cancellation_seen = true;
            is_cancellation = true;
        }
        if let Some(marker) = input.attrs.iter().find(|attr| is_input_marker(attr.path())) {
            return Err(support::unsupported(
                marker,
                "lifecycle hooks do not accept command input markers; declare only owned hook parameters",
            ));
        }
        if let Some(attr) = input
            .attrs
            .iter()
            .find(|attr| attr.path().is_ident("cfg") || attr.path().is_ident("cfg_attr"))
        {
            return Err(support::unsupported(
                attr,
                "conditional hook parameters are not supported",
            ));
        }
        crate::type_check::require_explicit_type(
            &input.ty,
            "lifecycle hooks need an explicit type; opaque, inferred and macro types are unsupported",
        )?;
        if matches!(support::ungroup(&input.ty), Type::Reference(_)) {
            return Err(support::unsupported(
                &input.ty,
                "borrowed hook parameters are unsupported; use an owned parameter type",
            ));
        }
        params.push(HookParameter {
            name: binding.ident.clone(),
            ty: (*input.ty).clone(),
            cancellation: is_cancellation,
        });
    }

    // `()`/absent returns are infallible hooks;
    // the typed descriptor still exposes the Result contract.
    let synthesized: Type =
        syn::parse_quote!(::core::result::Result<(), #facade::__internal::CommandError>);
    let (output, infallible) = match &sig.output {
        ReturnType::Default => (synthesized, true),
        ReturnType::Type(_, ty) if is_unit_type(ty) => (synthesized, true),
        ReturnType::Type(_, ty) if is_hook_result(ty) => ((**ty).clone(), false),
        ReturnType::Type(_, ty) => {
            return Err(support::unsupported(
                ty.as_ref(),
                "lifecycle hooks must return Result<(), CommandError>",
            ));
        }
    };
    Ok((params, output, infallible))
}

fn is_input_marker(path: &Path) -> bool {
    path.segments.last().is_some_and(|segment| {
        segment.ident == "arg"
            || segment.ident == "flag"
            || segment.ident == "args"
            || segment.ident == "globals"
    })
}

fn is_unit_type(ty: &Type) -> bool {
    matches!(support::ungroup(ty), Type::Tuple(tuple) if tuple.elems.is_empty())
}

fn is_hook_result(ty: &Type) -> bool {
    let Type::Path(ty_path) = support::ungroup(ty) else {
        return false;
    };
    if ty_path.qself.is_some() {
        return false;
    }
    let Some(segment) = ty_path.path.segments.last() else {
        return false;
    };
    if segment.ident != "Result" {
        return false;
    }
    let PathArguments::AngleBracketed(args) = &segment.arguments else {
        return false;
    };
    if args.args.len() != 2 {
        return false;
    }
    let mut args = args.args.iter();
    let unit_ok = matches!(
        args.next(),
        Some(GenericArgument::Type(Type::Tuple(tuple))) if tuple.elems.is_empty()
    );
    let error_ok = matches!(
        args.next(),
        Some(GenericArgument::Type(Type::Path(err)))
            if err.qself.is_none()
                && err
                    .path
                    .segments
                    .last()
                    .is_some_and(|last| last.ident == "CommandError")
    );
    unit_ok && error_ok
}

#[cfg(test)]
mod tests {
    use quote::ToTokens as _;
    use syn::{Path, Type};

    use super::{analyze as analyze_hook, is_hook_result, is_unit_type};

    fn facade() -> Path {
        syn::parse_quote!(::coconsole)
    }

    fn run_analyze(source: &str) -> Result<(Vec<String>, String, bool), String> {
        let function: syn::ItemFn = syn::parse_str(source).expect("fixture fn");
        analyze_hook(&function.sig, &facade())
            .map(|(params, output, infallible)| {
                (
                    params
                        .iter()
                        .map(|parameter| {
                            if parameter.cancellation {
                                format!("{}:cancellation", parameter.name)
                            } else {
                                parameter.name.to_string()
                            }
                        })
                        .collect(),
                    output.to_token_stream().to_string(),
                    infallible,
                )
            })
            .map_err(|error| error.to_string())
    }

    fn analyze_err(source: &str) -> String {
        match run_analyze(source) {
            Ok(_) => panic!("expected rejection for {source}"),
            Err(error) => error,
        }
    }

    #[test]
    fn analyze_classifies_params_and_returns() {
        let (params, output, infallible) = run_analyze("fn hook() {}").expect("bare hook");
        assert!(params.is_empty());
        assert!(output.contains("CommandError"), "{output}");
        assert!(infallible);

        let (params, _, infallible) = run_analyze("fn hook() -> () {}").expect("unit hook");
        assert!(params.is_empty());
        assert!(infallible);

        let (params, output, infallible) =
            run_analyze("fn hook(token: Config) -> Result<(), CommandError> {}")
                .expect("result hook");
        assert_eq!(params, ["token"]);
        assert!(output.contains("CommandError"), "{output}");
        assert!(!infallible);

        let (params, _, infallible) =
            run_analyze("fn hook(#[cancellation] token: CancellationToken, config: Config) {}")
                .expect("cancellation hook");
        assert_eq!(params, ["token:cancellation", "config"]);
        assert!(infallible);
    }

    #[test]
    fn analyze_rejections() {
        let cases: &[(&str, &str)] = &[
            (
                "fn hook() -> u8 {}",
                "lifecycle hooks must return Result<(), CommandError>",
            ),
            ("unsafe fn hook() {}", "lifecycle hooks cannot be unsafe"),
            (
                "const fn hook() {}",
                "lifecycle hooks cannot be const functions",
            ),
            (
                "extern \"C\" fn hook() {}",
                "lifecycle hooks cannot declare an explicit ABI",
            ),
            (
                "fn hook<T>() {}",
                "lifecycle hooks cannot declare generic parameters",
            ),
            (
                "fn hook() where u32: Sized {}",
                "lifecycle hooks cannot have a where clause",
            ),
            (
                "fn hook(x: &u32) {}",
                "borrowed hook parameters are unsupported; use an owned parameter type",
            ),
            (
                "fn hook(#[flag] x: u32) {}",
                "lifecycle hooks do not accept command input markers; declare only owned hook parameters",
            ),
            (
                "fn hook(#[cfg(feature = \"x\")] x: u32) {}",
                "conditional hook parameters are not supported",
            ),
            (
                "fn hook(#[cancellation] token: u32) {}",
                "the #[cancellation] hook parameter must be a CancellationToken",
            ),
            (
                "fn hook(#[cancellation] a: CancellationToken, #[cancellation] b: CancellationToken) {}",
                "declare only one #[cancellation] parameter",
            ),
            (
                "fn hook(#[cancellation(x)] token: CancellationToken) {}",
                "use bare #[cancellation] for the invocation cancellation token",
            ),
            (
                "fn hook(x: impl Sized) {}",
                "lifecycle hooks need an explicit type; opaque, inferred and macro types are unsupported",
            ),
        ];
        for (source, expected) in cases {
            let err = analyze_err(source);
            assert!(err.contains(expected), "{source}: {err}");
        }
    }

    #[test]
    fn hook_result_accepts_any_result_spelling() {
        // Deliberately broader than service `result_parts`: any path
        // whose last segment is `Result` with `()` + a `CommandError`
        // last segment. Pinning it keeps the two from being merged.
        for source in [
            "Result<(), CommandError>",
            "std::result::Result<(), CommandError>",
            "my::Result<(), CommandError>",
            "Result<(), crate::CommandError>",
        ] {
            let ty: Type = syn::parse_str(source).expect("fixture type");
            assert!(is_hook_result(&ty), "{source}");
        }
        for source in [
            "Result<u8, CommandError>",
            "Result<(), String>",
            "Result<()>",
            "Result<(), OtherError>",
            "u32",
        ] {
            let ty: Type = syn::parse_str(source).expect("fixture type");
            assert!(!is_hook_result(&ty), "{source}");
        }
    }

    #[test]
    fn unit_type_ungroups_parens() {
        for (source, expected) in [
            ("()", true),
            ("(())", true),
            ("(u32,)", false),
            ("u32", false),
        ] {
            let ty: Type = syn::parse_str(source).expect("fixture type");
            assert_eq!(is_unit_type(&ty), expected, "{source}");
        }
    }
}
