use syn::{Result, ReturnType, Type};

pub(crate) fn require_explicit_type(ty: &Type) -> Result<()> {
    match ungroup(ty) {
        Type::ImplTrait(_) | Type::Infer(_) | Type::Macro(_) | Type::Verbatim(_) => {
            return Err(crate::support::unsupported(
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

pub(crate) fn ungroup(mut ty: &Type) -> &Type {
    loop {
        ty = match ty {
            Type::Paren(value) => &value.elem,
            Type::Group(value) => &value.elem,
            _ => return ty,
        };
    }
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
