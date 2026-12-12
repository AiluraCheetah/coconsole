//! Recursively validates service-constructor signatures and explicit types.
//! The deep `require_explicit_type` here recurses into nested types;
//! `signature::require_explicit_type` is the shallow top-level-only check.

use syn::{Result, ReturnType, Type};

use crate::support::ungroup;

pub(crate) fn require_explicit_type(ty: &Type, message: &str) -> Result<()> {
    match ungroup(ty) {
        Type::ImplTrait(_) | Type::Infer(_) | Type::Macro(_) | Type::Verbatim(_) => {
            return Err(crate::support::unsupported(ty, message));
        }
        Type::Array(t) => require_explicit_type(&t.elem, message)?,
        Type::FnPtr(t) => {
            for input in &t.inputs {
                require_explicit_type(&input.ty, message)?;
            }
            if let ReturnType::Type(_, ret) = &t.output {
                require_explicit_type(ret, message)?;
            }
        }
        Type::Paren(t) => require_explicit_type(&t.elem, message)?,
        Type::Path(t) => {
            if let Some(qself) = &t.qself {
                require_explicit_type(&qself.ty, message)?;
            }
            for segment in &t.path.segments {
                match &segment.arguments {
                    syn::PathArguments::None => {}
                    syn::PathArguments::AngleBracketed(args) => {
                        for arg in &args.args {
                            if let syn::GenericArgument::Type(inner) = arg {
                                require_explicit_type(inner, message)?;
                            }
                        }
                    }
                    syn::PathArguments::Parenthesized(args) => {
                        for input in &args.inputs {
                            require_explicit_type(&input.ty, message)?;
                        }
                        if let ReturnType::Type(_, ret) = &args.output {
                            require_explicit_type(ret, message)?;
                        }
                    }
                }
            }
        }
        Type::Ptr(t) => require_explicit_type(&t.elem, message)?,
        Type::Reference(t) => require_explicit_type(&t.elem, message)?,
        Type::Slice(t) => require_explicit_type(&t.elem, message)?,
        Type::Tuple(t) => {
            for elem in &t.elems {
                require_explicit_type(elem, message)?;
            }
        }
        Type::TraitObject(t) => {
            for bound in &t.bounds {
                if let syn::TypeParamBound::Trait(bound) = bound {
                    for segment in &bound.path.segments {
                        if let syn::PathArguments::AngleBracketed(args) = &segment.arguments {
                            for arg in &args.args {
                                if let syn::GenericArgument::Type(inner) = arg {
                                    require_explicit_type(inner, message)?;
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

pub(crate) fn validate_signature(sig: &syn::Signature) -> syn::Result<()> {
    if let syn::Safety::Unsafe(unsafety) = &sig.safety {
        return Err(crate::support::unsupported(
            unsafety,
            "service constructors cannot be unsafe",
        ));
    }
    if !sig.generics.params.is_empty() {
        return Err(crate::support::unsupported(
            &sig.generics,
            "service constructors cannot declare generic parameters",
        ));
    }
    if let Some(clause) = &sig.generics.where_clause {
        return Err(crate::support::unsupported(
            clause,
            "service constructors cannot have a where clause",
        ));
    }
    if let Some(variadic) = &sig.variadic {
        return Err(crate::support::unsupported(
            variadic,
            "service constructors cannot be variadic",
        ));
    }
    if let Some(abi) = &sig.abi {
        return Err(crate::support::unsupported(
            abi,
            "service constructors cannot declare an explicit ABI",
        ));
    }
    Ok(())
}
