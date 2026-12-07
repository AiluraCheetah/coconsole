//! Classify syntax without resolving Rust types or building adapters.

use syn::{Attribute, FnArg, Ident, Pat, Result, ReturnType, Signature, Type};

use crate::support::unsupported;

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
    Injected,
}

pub(crate) struct Parameter<'a> {
    pub(crate) name: &'a Ident,
    pub(crate) ty: &'a Type,
    pub(crate) source: Source,
    /// Preserve marker arguments for the feature that owns their grammar.
    pub(crate) marker: Option<&'a Attribute>,
}

pub(crate) enum Return<'a> {
    ImplicitUnit,
    /// Preserve the declared type unchanged; Rust must resolve its identity
    /// and check compatibility, including aliases and relative paths.
    Declared(&'a Type),
}

pub(crate) struct Analysis<'a> {
    pub(crate) mode: Mode,
    pub(crate) parameters: Vec<Parameter<'a>>,
    pub(crate) output: Return<'a>,
}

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

fn ungroup(mut ty: &Type) -> &Type {
    loop {
        ty = match ty {
            Type::Paren(value) => &value.elem,
            Type::Group(value) => &value.elem,
            _ => return ty,
        };
    }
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
