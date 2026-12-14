//! Subtype classification for `#[validate(...)]`: the spelled
//! primitive family of a field type, plus `Option` detection.
//! One taxonomy only — [`Family`] — used for compatibility
//! enforcement; generation itself is fixed
//! per rule module.

use syn::Type;

use super::Family;
use super::support::{single_argument, ungroup};

const NUMERIC_SPELLINGS: &[&str] = &[
    "u8", "u16", "u32", "u64", "u128", "usize", "i8", "i16", "i32", "i64", "i128", "isize", "f32",
    "f64",
];

fn spelled_last(ty: &Type) -> Option<String> {
    let Type::Path(path) = ungroup(ty) else {
        return None;
    };
    if path.qself.is_some() {
        return None;
    }
    path.path.segments.last().map(|segment| {
        let raw = segment.ident.to_string();
        raw.strip_prefix("r#").unwrap_or(&raw).to_string()
    })
}

pub(super) fn family_of(ty: &Type) -> Option<Family> {
    let inner = single_argument(
        ty,
        &[
            &["Option"],
            &["std", "option", "Option"],
            &["core", "option", "Option"],
        ],
    )
    .unwrap_or(ty);
    if matches!(inner, Type::Array(_)) || spelled_last(inner).as_deref() == Some("Vec") {
        return Some(Family::Collections);
    }
    match spelled_last(inner).as_deref() {
        Some(name) if NUMERIC_SPELLINGS.contains(&name) => Some(Family::Numeric),
        Some("String") => Some(Family::Text),
        Some("char") => Some(Family::Char),
        Some("bool") => Some(Family::Bool),
        _ => None,
    }
}

/// Whether the field spells `Option<T>` — the one structural fact
/// generation needs (rules check the inner value when present).
pub(super) fn is_option_type(ty: &Type) -> bool {
    single_argument(
        ty,
        &[
            &["Option"],
            &["std", "option", "Option"],
            &["core", "option", "Option"],
        ],
    )
    .is_some()
}
