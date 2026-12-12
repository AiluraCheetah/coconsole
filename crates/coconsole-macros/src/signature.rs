//! Classifies syntax without resolving Rust types or building adapters.

use syn::{Attribute, FnArg, Ident, Pat, Result, ReturnType, Signature, Type};

use crate::support::{ungroup, unsupported};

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

/// Classifies a handler signature by syntax only; no type resolution.
pub(crate) fn analyze(signature: &Signature) -> Result<Analysis<'_>> {
    if let syn::Safety::Unsafe(unsafety) = &signature.safety {
        return Err(unsupported(unsafety, "command handlers cannot be unsafe"));
    }
    if !signature.generics.params.is_empty() {
        return Err(unsupported(
            &signature.generics,
            "command handlers cannot declare generic parameters",
        ));
    }
    if let Some(clause) = &signature.generics.where_clause {
        return Err(unsupported(
            clause,
            "command handlers cannot have a where clause",
        ));
    }
    if let Some(variadic) = &signature.variadic {
        return Err(unsupported(variadic, "command handlers cannot be variadic"));
    }

    let parameters: Vec<_> = signature
        .inputs
        .iter()
        .map(parameter)
        .collect::<Result<_>>()?;
    if let Some(repeated) = parameters
        .iter()
        .filter(|parameter| parameter.source == Source::Globals)
        .nth(1)
    {
        return Err(unsupported(
            repeated.marker.expect("globals marker"),
            "declare only one #[globals] parameter",
        ));
    }
    if let Some(repeated) = parameters
        .iter()
        .filter(|parameter| parameter.source == Source::Cancellation)
        .nth(1)
    {
        return Err(unsupported(
            repeated.marker.expect("cancellation marker"),
            "declare only one #[cancellation] parameter",
        ));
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
    let FnArg::Typed(input) = input else {
        return Err(unsupported(
            input,
            "command handlers cannot take a self receiver",
        ));
    };
    let Pat::Ident(name) = input.pat.as_ref() else {
        return Err(unsupported(
            &input.pat,
            "use a named command parameter without destructuring",
        ));
    };
    if name.by_ref.is_some() || name.subpat.is_some() {
        return Err(unsupported(
            &input.pat,
            "use a plain or mutable parameter name",
        ));
    }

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
