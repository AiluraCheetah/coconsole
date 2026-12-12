//! Service-constructor parameter collection: signatures, dependencies,
//! and marker stripping.

use syn::{FnArg, Ident, ItemFn, Result, Signature, Type};

use super::deps::{DepKind, DepOwnership, dependency_kind};

pub(super) struct Dep {
    pub(super) name: syn::LitStr,
    pub(super) service_ty: Type,
    pub(super) kind: DepKind,
    pub(super) ownership: DepOwnership,
    pub(super) full_ty: Type,
}

/// Collects constructor parameters into dependency descriptors, their
/// declared types, and argument identifiers (index-aligned).
pub(super) fn collect_deps(sig: &Signature) -> Result<(Vec<Dep>, Vec<Type>, Vec<Ident>)> {
    let mut deps = Vec::new();
    let mut dep_types = Vec::new();
    let mut dep_arg_names = Vec::new();
    for input in &sig.inputs {
        let (input, binding) = crate::signature::named_typed_param(
            input,
            "service constructors cannot take a self receiver",
            "use a named service dependency without destructuring",
            "use a plain or mutable dependency name",
        )?;
        crate::type_check::validate_param_tail(
            input,
            is_input_marker,
            "service constructors do not accept command input markers; declare only service dependencies",
            "conditional service dependency parameters are not supported",
            "service constructors need an explicit type; opaque, inferred and macro types are unsupported",
            "borrowed service dependencies are unsupported; use an owned dependency type",
        )?;

        let raw = binding.ident.to_string();
        // #[inject(key = "…")] overrides the
        // parameter-name identity, so the Rust name may change freely.
        let declared = inject_key(&input.attrs)
            .unwrap_or_else(|| raw.strip_prefix("r#").unwrap_or(&raw).to_string());
        let (kind, service_ty, ownership) = dependency_kind(&input.ty)?;
        deps.push(Dep {
            name: syn::LitStr::new(&declared, binding.ident.span()),
            service_ty,
            kind,
            ownership,
            full_ty: (*input.ty).clone(),
        });
        dep_types.push((*input.ty).clone());
        dep_arg_names.push(binding.ident.clone());
    }
    Ok((deps, dep_types, dep_arg_names))
}

pub(super) fn is_input_marker(path: &syn::Path) -> bool {
    path.is_ident("arg")
        || path.is_ident("flag")
        || path.is_ident("args")
        || path.is_ident("globals")
        || path.is_ident("cancellation")
}

pub(super) fn strip_markers(function: &mut ItemFn) {
    for argument in &mut function.sig.inputs {
        if let FnArg::Typed(argument) = argument {
            argument.attrs.retain(|attr| {
                !is_input_marker(attr.path())
                    && !attr
                        .path()
                        .segments
                        .last()
                        .is_some_and(|segment| segment.ident == "inject")
            });
        }
    }
}

/// Extracts `key = "…"` from `#[inject(key = "…")]`.
fn inject_key(attrs: &[syn::Attribute]) -> Option<String> {
    let attr = attrs.iter().find(|attr| {
        attr.path()
            .segments
            .last()
            .is_some_and(|segment| segment.ident == "inject")
    })?;
    let mut key = None;
    let _ = attr.parse_nested_meta(|meta| {
        if meta.path.is_ident("key") {
            let value: syn::LitStr = meta.value()?.parse()?;
            key = Some(value.value());
        }
        Ok(())
    });
    key
}

#[cfg(test)]
mod tests {
    use syn::{FnArg, ItemFn};

    use super::{collect_deps, inject_key};

    fn first_attrs(source: &str) -> Vec<syn::Attribute> {
        let function: ItemFn = syn::parse_str(source).expect("fixture fn");
        let FnArg::Typed(typed) = &function.sig.inputs[0] else {
            panic!("typed parameter");
        };
        typed.attrs.clone()
    }

    #[test]
    fn inject_key_extraction() {
        let bare = first_attrs("fn make(#[inject(key = \"cfg\")] x: Config) {}");
        assert_eq!(inject_key(&bare).as_deref(), Some("cfg"));

        let qualified = first_attrs("fn make(#[foo::inject(key = \"cfg\")] x: Config) {}");
        assert_eq!(inject_key(&qualified).as_deref(), Some("cfg"));

        let absent = first_attrs("fn make(x: Config) {}");
        assert_eq!(inject_key(&absent), None);

        let keyless = first_attrs("fn make(#[inject] x: Config) {}");
        assert_eq!(inject_key(&keyless), None);
    }

    #[test]
    fn collect_deps_applies_inject_key_identity() {
        let function: ItemFn = syn::parse_str(
            "fn make(#[inject(key = \"cfg\")] renamed: Config, other: std::sync::Arc<Db>) {}",
        )
        .expect("fixture fn");
        let (deps, _types, _names) = collect_deps(&function.sig).expect("collect deps");
        let names: Vec<String> = deps.iter().map(|dep| dep.name.value()).collect();
        assert_eq!(names, ["cfg", "other"]);
    }
}
