//! Classifies syntax without resolving Rust types or building adapters.

use syn::{Attribute, FnArg, Ident, Pat, Result, ReturnType, Signature, Type};

use crate::support::{ungroup, unsupported};
use coconsole_validation::macro_support::Validators;

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Mode {
    Sync,
    Async,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Source {
    Positional,
    Flag,
    Grouped,
    Globals,
    Cancellation,
    Injected,
}

pub(crate) struct Parameter<'a> {
    pub(crate) name: &'a Ident,
    pub(crate) ty: &'a Type,
    pub(crate) source: Source,
    /// The marker arguments preserved for the feature that owns their grammar.
    pub(crate) marker: Option<&'a Attribute>,
    /// Validators declared via `#[validate(...)]` (empty when absent).
    pub(crate) validators: Validators,
}

pub(crate) enum Return<'a> {
    ImplicitUnit,
    /// The declared type preserved unchanged, with its identity resolved and
    /// compatibility checked by Rust, including aliases and relative paths.
    Declared(&'a Type),
}

pub(crate) struct Analysis<'a> {
    pub(crate) mode: Mode,
    pub(crate) parameters: Vec<Parameter<'a>>,
    pub(crate) output: Return<'a>,
}

/// Where the explicit-ABI diagnostic sits in an owner's check order.
#[derive(Clone, Copy)]
pub(crate) enum AbiCheck {
    Never,
    BeforeGenerics,
    AfterVariadic,
}

/// Ordering/shape rules for one owner's signature-head validation.
pub(crate) struct HeadRules {
    /// Diagnostic subject, e.g. `command handlers`.
    pub owner: &'static str,
    /// Variadic is diagnosed before unsafe/ABI (a C-variadic hook is
    /// also unsafe and extern, which would shadow the variadic error).
    pub variadic_first: bool,
    /// Reject `const` functions (hooks only).
    pub check_const: bool,
    /// Where the explicit-ABI check sits, if anywhere.
    pub abi: AbiCheck,
}

/// Validates the signature head (safety, constness, ABI, generics,
/// where clause, variadic) in the owner's pinned diagnostic order.
pub(crate) fn validate_head(sig: &Signature, rules: &HeadRules) -> Result<()> {
    let owner = rules.owner;
    let check_variadic = |sig: &Signature| -> Result<()> {
        match &sig.variadic {
            Some(variadic) => Err(unsupported(
                variadic,
                &format!("{owner} cannot be variadic"),
            )),
            None => Ok(()),
        }
    };
    if rules.variadic_first {
        check_variadic(sig)?;
    }
    if let syn::Safety::Unsafe(unsafety) = &sig.safety {
        return Err(unsupported(unsafety, &format!("{owner} cannot be unsafe")));
    }
    if rules.check_const
        && let Some(constness) = &sig.constness
    {
        return Err(unsupported(
            constness,
            &format!("{owner} cannot be const functions"),
        ));
    }
    if matches!(rules.abi, AbiCheck::BeforeGenerics)
        && let Some(abi) = &sig.abi
    {
        return Err(unsupported(
            abi,
            &format!("{owner} cannot declare an explicit ABI"),
        ));
    }
    if !sig.generics.params.is_empty() {
        return Err(unsupported(
            &sig.generics,
            &format!("{owner} cannot declare generic parameters"),
        ));
    }
    if let Some(clause) = &sig.generics.where_clause {
        return Err(unsupported(
            clause,
            &format!("{owner} cannot have a where clause"),
        ));
    }
    if !rules.variadic_first {
        check_variadic(sig)?;
    }
    if matches!(rules.abi, AbiCheck::AfterVariadic)
        && let Some(abi) = &sig.abi
    {
        return Err(unsupported(
            abi,
            &format!("{owner} cannot declare an explicit ABI"),
        ));
    }
    Ok(())
}

/// Unpacks one typed parameter, rejecting receivers, destructuring,
/// and by-ref/subpattern bindings with the owner's messages.
pub(crate) fn named_typed_param<'a>(
    input: &'a FnArg,
    self_message: &str,
    destructure_message: &str,
    by_ref_message: &str,
) -> Result<(&'a syn::PatType, &'a syn::PatIdent)> {
    let FnArg::Typed(typed) = input else {
        return Err(unsupported(input, self_message));
    };
    let Pat::Ident(binding) = typed.pat.as_ref() else {
        return Err(unsupported(&typed.pat, destructure_message));
    };
    if binding.by_ref.is_some() || binding.subpat.is_some() {
        return Err(unsupported(&typed.pat, by_ref_message));
    }
    Ok((typed, binding))
}

/// Classifies a handler signature by syntax only; no type resolution.
pub(crate) fn analyze(signature: &Signature) -> Result<Analysis<'_>> {
    validate_head(
        signature,
        &HeadRules {
            owner: "command handlers",
            variadic_first: false,
            check_const: false,
            abi: AbiCheck::Never,
        },
    )?;

    let parameters: Vec<_> = signature
        .inputs
        .iter()
        .map(parameter)
        .collect::<Result<_>>()?;
    for (source, message) in [
        (Source::Globals, "declare only one #[globals] parameter"),
        (
            Source::Cancellation,
            "declare only one #[cancellation] parameter",
        ),
    ] {
        if let Some(repeated) = parameters
            .iter()
            .filter(|parameter| parameter.source == source)
            .nth(1)
        {
            return Err(unsupported(
                repeated.marker.expect("repeated marker"),
                message,
            ));
        }
    }
    let output = match &signature.output {
        ReturnType::Default => Return::ImplicitUnit,
        ReturnType::Type(_, ty) => {
            require_explicit_type(ty)?;
            Return::Declared(ty)
        }
    };

    Ok(Analysis {
        mode: if signature.asyncness.is_some() {
            Mode::Async
        } else {
            Mode::Sync
        },
        parameters,
        output,
    })
}

fn parameter(input: &FnArg) -> Result<Parameter<'_>> {
    let (input, name) = named_typed_param(
        input,
        "command handlers cannot take a self receiver",
        "use a named command parameter without destructuring",
        "use a plain or mutable parameter name",
    )?;

    let (source, marker) = input_marker(&input.attrs, "command parameter")?;

    require_explicit_type(&input.ty)?;
    if let (Source::Globals, Some(marker)) = (&source, marker)
        && !matches!(marker.meta, syn::Meta::Path(_))
    {
        return Err(unsupported(
            marker,
            "use bare #[globals] for the application flag group",
        ));
    }
    if let (Source::Cancellation, Some(marker)) = (&source, marker)
        && !matches!(marker.meta, syn::Meta::Path(_))
    {
        return Err(unsupported(
            marker,
            "use bare #[cancellation] for the invocation cancellation token",
        ));
    }
    if source == Source::Cancellation && !is_cancellation_token_type(&input.ty) {
        return Err(unsupported(
            &input.ty,
            "the #[cancellation] parameter must be a CancellationToken",
        ));
    }
    let validators = if matches!(source, Source::Positional | Source::Flag) {
        coconsole_validation::macro_support::parse_validate_attribute(&input.attrs, &input.ty)?
    } else if let Some(attr) = input
        .attrs
        .iter()
        .find(|attr| attr.path().is_ident("validate"))
    {
        return Err(unsupported(
            attr,
            "#[validate(...)] requires an #[arg] or #[flag] input; \
             declare it on Args struct fields for grouped inputs",
        ));
    } else {
        Validators::new()
    };
    if source == Source::Injected && matches!(ungroup(&input.ty), Type::Reference(_)) {
        return Err(unsupported(
            &input.ty,
            "borrowed command injection is unsupported; use an owned service type",
        ));
    }

    Ok(Parameter {
        name: &name.ident,
        ty: &input.ty,
        source,
        marker,
        validators,
    })
}

/// Maps a parameter's marker attribute to its source (`Injected` when unmarked); rejects multiple markers.
pub(crate) fn input_marker<'a>(
    attrs: &'a [Attribute],
    target: &str,
) -> Result<(Source, Option<&'a Attribute>)> {
    let mut source = Source::Injected;
    let mut marker = None;
    for attr in attrs {
        let path = attr.path();
        let next = if path.is_ident("arg") {
            Source::Positional
        } else if path.is_ident("flag") {
            Source::Flag
        } else if path.is_ident("args") {
            Source::Grouped
        } else if path.is_ident("globals") {
            Source::Globals
        } else if path.is_ident("cancellation") {
            Source::Cancellation
        } else {
            continue;
        };
        if marker.is_some() {
            return Err(unsupported(
                attr,
                &format!("use only one input marker per {target}"),
            ));
        }
        source = next;
        marker = Some(attr);
    }

    Ok((source, marker))
}

/// Returns whether the declared type names `CancellationToken` as its final
/// path segment. Aliases are not resolved: the marker contract is that the
/// parameter is written with the token type itself (in any qualified
/// spelling), so a same-named user service cannot be mistaken for the
/// invocation token.
pub(crate) fn is_cancellation_token_type(ty: &Type) -> bool {
    let Type::Path(type_path) = ungroup(ty) else {
        return false;
    };
    type_path.qself.is_none()
        && type_path
            .path
            .segments
            .last()
            .is_some_and(|segment| segment.ident == "CancellationToken")
}

pub(crate) fn require_explicit_type(ty: &Type) -> Result<()> {
    match ungroup(ty) {
        Type::ImplTrait(_) | Type::Infer(_) | Type::Macro(_) | Type::Verbatim(_) => {
            Err(unsupported(
                ty,
                "command signatures need an explicit type; opaque, inferred and macro types are unsupported",
            ))
        }
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use quote::ToTokens as _;
    use syn::{Attribute, ItemFn, Signature};

    use super::{
        Analysis, Mode, Return, Source, analyze, input_marker, is_cancellation_token_type,
        require_explicit_type,
    };

    fn signature(source: &str) -> Signature {
        syn::parse_str::<ItemFn>(source).expect("fixture fn").sig
    }

    fn with_analysis<R>(source: &str, check: impl FnOnce(&Analysis<'_>) -> R) -> R {
        let signature = signature(source);
        let analysis = analyze(&signature).expect("analysis");
        check(&analysis)
    }

    fn analyze_err(source: &str) -> String {
        match analyze(&signature(source)) {
            Ok(_) => panic!("expected rejection for {source}"),
            Err(error) => error.to_string(),
        }
    }

    #[test]
    fn modes_outputs_and_sources() {
        with_analysis(
            "fn handler(#[arg] count: u32, #[flag] verbose: bool, config: Config, #[globals] globals: FlagGroup, #[cancellation] token: CancellationToken) -> u32 {}",
            |analysis| {
                assert_eq!(analysis.mode, Mode::Sync);
                let sources: Vec<String> = analysis
                    .parameters
                    .iter()
                    .map(|parameter| format!("{:?}", parameter.source))
                    .collect();
                assert_eq!(
                    sources,
                    ["Positional", "Flag", "Injected", "Globals", "Cancellation"]
                );
                let names: Vec<String> = analysis
                    .parameters
                    .iter()
                    .map(|parameter| parameter.name.to_string())
                    .collect();
                assert_eq!(names, ["count", "verbose", "config", "globals", "token"]);
                match &analysis.output {
                    Return::Declared(ty) => {
                        assert_eq!(ty.to_token_stream().to_string(), "u32")
                    }
                    Return::ImplicitUnit => panic!("expected a declared return"),
                }
            },
        );

        with_analysis("async fn handler() {}", |analysis| {
            assert_eq!(analysis.mode, Mode::Async);
            assert!(matches!(analysis.output, Return::ImplicitUnit));
            assert!(analysis.parameters.is_empty());
        });
    }

    #[test]
    fn analyze_rejects_unsupported_shapes() {
        let cases: &[(&str, &str)] = &[
            (
                "unsafe fn handler() {}",
                "command handlers cannot be unsafe",
            ),
            (
                "fn handler<T>() {}",
                "command handlers cannot declare generic parameters",
            ),
            (
                "fn handler() where u32: Sized {}",
                "command handlers cannot have a where clause",
            ),
            (
                "fn handler((a, b): (u32, u32)) {}",
                "use a named command parameter without destructuring",
            ),
            (
                "fn handler(ref a: u32) {}",
                "use a plain or mutable parameter name",
            ),
            (
                "fn handler(#[arg] #[flag] a: u32) {}",
                "use only one input marker per command parameter",
            ),
            (
                "fn handler(#[globals] a: A, #[globals] b: B) {}",
                "declare only one #[globals] parameter",
            ),
            (
                "fn handler(#[cancellation] a: CancellationToken, #[cancellation] b: CancellationToken) {}",
                "declare only one #[cancellation] parameter",
            ),
            (
                "fn handler(#[cancellation] token: u32) {}",
                "the #[cancellation] parameter must be a CancellationToken",
            ),
            (
                "fn handler(#[cancellation(x)] token: CancellationToken) {}",
                "use bare #[cancellation] for the invocation cancellation token",
            ),
            (
                "fn handler(#[globals(x)] globals: FlagGroup) {}",
                "use bare #[globals] for the application flag group",
            ),
            (
                "fn handler(a: &u32) {}",
                "borrowed command injection is unsupported; use an owned service type",
            ),
            (
                "fn handler(a: impl Sized) {}",
                "command signatures need an explicit type; opaque, inferred and macro types are unsupported",
            ),
            (
                "fn handler() -> impl Sized {}",
                "command signatures need an explicit type; opaque, inferred and macro types are unsupported",
            ),
        ];
        for (source, expected) in cases {
            let err = analyze_err(source);
            assert!(err.contains(expected), "{source}: {err}");
        }
    }

    #[test]
    fn validate_head_orders_diagnostics_per_owner() {
        use super::{AbiCheck, HeadRules, validate_head};

        let command_rules = HeadRules {
            owner: "command handlers",
            variadic_first: false,
            check_const: false,
            abi: AbiCheck::Never,
        };
        // Unsafe precedes generics for command handlers.
        let err = validate_head(&signature("unsafe fn handler<T>() {}"), &command_rules)
            .expect_err("unsafe first");
        assert_eq!(err.to_string(), "command handlers cannot be unsafe");

        let service_rules = HeadRules {
            owner: "service constructors",
            variadic_first: false,
            check_const: false,
            abi: AbiCheck::AfterVariadic,
        };
        // Generics precede the ABI check for services.
        let err = validate_head(&signature("extern \"C\" fn make<T>() {}"), &service_rules)
            .expect_err("generics first");
        assert_eq!(
            err.to_string(),
            "service constructors cannot declare generic parameters"
        );

        let hook_rules = HeadRules {
            owner: "lifecycle hooks",
            variadic_first: true,
            check_const: true,
            abi: AbiCheck::BeforeGenerics,
        };
        // Unsafe precedes ABI for hooks; const precedes ABI too.
        let err = validate_head(&signature("unsafe extern \"C\" fn hook() {}"), &hook_rules)
            .expect_err("unsafe first");
        assert_eq!(err.to_string(), "lifecycle hooks cannot be unsafe");
        let err = validate_head(&signature("const extern \"C\" fn hook() {}"), &hook_rules)
            .expect_err("const first");
        assert_eq!(err.to_string(), "lifecycle hooks cannot be const functions");
    }

    #[test]
    fn input_marker_defaults_to_injected() {
        let function: ItemFn =
            syn::parse_str("fn handler(#[doc = \"note\"] a: u32) {}").expect("fixture fn");
        let syn::FnArg::Typed(typed) = &function.sig.inputs[0] else {
            panic!("typed parameter");
        };
        let (source, marker) = input_marker(&typed.attrs, "thing").expect("marker");
        assert_eq!(source, Source::Injected);
        assert!(marker.is_none());

        let attrs: &[Attribute] = &[];
        let (source, marker) = input_marker(attrs, "thing").expect("marker");
        assert_eq!(source, Source::Injected);
        assert!(marker.is_none());
    }

    #[test]
    fn cancellation_token_type_uses_final_segment_only() {
        for source in [
            "CancellationToken",
            "crate::CancellationToken",
            "(CancellationToken)",
        ] {
            let ty: syn::Type = syn::parse_str(source).expect("fixture type");
            assert!(is_cancellation_token_type(&ty), "{source}");
        }
        for source in ["u32", "Vec<CancellationToken>", "MyCancellationToken"] {
            let ty: syn::Type = syn::parse_str(source).expect("fixture type");
            assert!(!is_cancellation_token_type(&ty), "{source}");
        }
    }

    #[test]
    fn shallow_explicit_check_rejects_only_top_level_opaque() {
        // The shallow check is deliberately top-level only: nested
        // `impl` under a named path passes here (the deep
        // `type_check` recursion serves services/hooks instead).
        for source in ["Vec<impl Sized>", "u32", "(bool)"] {
            let ty: syn::Type = syn::parse_str(source).expect("fixture type");
            assert!(require_explicit_type(&ty).is_ok(), "{source}");
        }
        for source in ["impl Sized", "_"] {
            let ty: syn::Type = syn::parse_str(source).expect("fixture type");
            let err = require_explicit_type(&ty).expect_err("opaque type");
            assert!(
                err.to_string().contains("need an explicit type"),
                "{source}"
            );
        }
    }
}
