//! Shared bound-parsing and generation states for the
//! numeric (`int`/`float`) and length (`string`/
//! `collections`) rules: one implementation of parsing,
//! ordering checks, and entry-point generation per
//! archetype, parameterized by rule id and target module.
//! Per-type rule modules in `rules/` contain only their
//! descriptors over these states.

use proc_macro2::TokenStream;
use quote::quote;
use syn::{Expr, Ident, Meta, Result};

use super::support::{list_options, unsupported};
use super::{GenCtx, RuleState};

pub(super) fn parse_numeric_bound(
    option: &Meta,
    slot: &mut Option<Expr>,
    rule: &str,
    label: &str,
) -> Result<()> {
    let Meta::NameValue(value) = option else {
        let message = format!("{rule} bound needs a value; write {rule}(min = ...)");
        return Err(unsupported(option, &message));
    };
    if slot.is_some() {
        let message = format!("duplicate `{rule}` bound");
        return Err(unsupported(option.path(), &message));
    }
    if numeric_literal(&value.value).is_none() {
        let message = format!("validate `{rule}` bound `{label}` needs a numeric literal");
        return Err(unsupported(&value.value, &message));
    }
    *slot = Some(value.value.clone());
    Ok(())
}

pub(super) fn parse_length_bound(
    option: &Meta,
    slot: &mut Option<Expr>,
    rule: &str,
    label: &str,
) -> Result<()> {
    let Meta::NameValue(value) = option else {
        let message = format!("{rule} bound needs a value; write {rule}(min_length = ...)");
        return Err(unsupported(option, &message));
    };
    if slot.is_some() {
        let message = format!("duplicate `{rule}` bound");
        return Err(unsupported(option.path(), &message));
    }
    length_literal(
        &value.value,
        &format!("validate `{rule}` bound `{label}` needs a non-negative integer length"),
    )?;
    *slot = Some(value.value.clone());
    Ok(())
}

pub(super) fn check_numeric_ordering(bounds: &BoundsState, rule: &str) -> Result<()> {
    if let (Some(min_expr), Some(max_expr)) = (&bounds.min, &bounds.max)
        && let (Some(min), Some(max)) = (numeric_literal(min_expr), numeric_literal(max_expr))
        && numeric_greater(&min, &max)
    {
        return Err(unsupported(
            max_expr,
            format!("validate `{rule}` max must not be less than `min`"),
        ));
    }
    Ok(())
}

pub(super) fn check_length_ordering(length: &LengthState, rule: &str) -> Result<()> {
    let modes: [(&str, &Option<Expr>, &Option<Expr>); 4] = [
        ("", &length.min_length, &length.max_length),
        ("bytes ", &length.bytes_min_length, &length.bytes_max_length),
        ("utf16 ", &length.utf16_min_length, &length.utf16_max_length),
        (
            "graphemes ",
            &length.graphemes_min_length,
            &length.graphemes_max_length,
        ),
    ];
    for (prefix, min, max) in modes {
        if let (Some(min_expr), Some(max_expr)) = (min, max)
            && let (Some(min_length), Some(max_length)) =
                (length_value(min_expr), length_value(max_expr))
            && max_length < min_length
        {
            return Err(unsupported(
                max_expr,
                format!(
                    "validate `{rule}` {prefix}max_length must not be less than `{prefix}min_length`"
                ),
            ));
        }
    }
    Ok(())
}

/// Shared numeric-bounds state for the int/float rules:
/// one implementation of parsing, ordering, and generation,
/// parameterized by rule id (for diagnostics) and target
/// entry-point module under `types` (for generation). Per-type
/// rule modules contain only their descriptor — no duplicated
/// bound logic to drift apart.
pub(super) struct BoundsState {
    rule: &'static str,
    target: &'static str,
    pub min: Option<Expr>,
    pub max: Option<Expr>,
}

impl BoundsState {
    pub(super) fn new(rule: &'static str, target: &'static str) -> Self {
        Self {
            rule,
            target,
            min: None,
            max: None,
        }
    }

    pub(super) fn parse_bound(&mut self, option: &Meta) -> Result<()> {
        let label = bound_label(option, self.rule)?;
        let slot = if label == "min" {
            &mut self.min
        } else {
            &mut self.max
        };
        parse_numeric_bound(option, slot, self.rule, label)
    }

    fn is_empty(&self) -> bool {
        self.min.is_none() && self.max.is_none()
    }
}

impl RuleState for BoundsState {
    fn parse(&mut self, option: &Meta) -> Result<()> {
        let example = format!("{}(min = ..., max = ...)", self.rule);
        let needs = format!(
            "validate option `{}` needs at least one of `min`/`max`",
            self.rule
        );
        parse_bound_list(
            option,
            self.rule,
            &example,
            !self.is_empty(),
            &needs,
            |bound| self.parse_bound(bound),
        )
    }

    fn option_span(&self, option: &str) -> Option<Expr> {
        (option == self.rule)
            .then(|| self.min.clone().or_else(|| self.max.clone()))
            .flatten()
    }

    fn check_bounds(&self) -> Result<()> {
        check_numeric_ordering(self, self.rule)
    }

    fn generate(&self, ctx: &GenCtx) -> Vec<TokenStream> {
        let target = Ident::new(self.target, ctx.ident.span());
        let config = ctx.config;
        let canonical = ctx.canonical;
        let access = &ctx.access;
        let mut out = Vec::new();
        if let Some(min) = &self.min {
            out.push(quote!(#config::types::#target::check_min(#access, &(#min), #canonical)?;));
        }
        if let Some(max) = &self.max {
            out.push(quote!(#config::types::#target::check_max(#access, &(#max), #canonical)?;));
        }
        out
    }
}

/// Shared length-bounds state for the string/collections
/// rules, parameterized like [`BoundsState`]. String also
/// carries garde's alternate length modes (`bytes`, `utf16`,
/// `graphemes`) as prefixed bounds; collections rejects them
/// at parse time.
pub(super) struct LengthState {
    rule: &'static str,
    target: &'static str,
    pub min_length: Option<Expr>,
    pub max_length: Option<Expr>,
    pub bytes_min_length: Option<Expr>,
    pub bytes_max_length: Option<Expr>,
    pub utf16_min_length: Option<Expr>,
    pub utf16_max_length: Option<Expr>,
    pub graphemes_min_length: Option<Expr>,
    pub graphemes_max_length: Option<Expr>,
}

impl LengthState {
    pub(super) fn new(rule: &'static str, target: &'static str) -> Self {
        Self {
            rule,
            target,
            min_length: None,
            max_length: None,
            bytes_min_length: None,
            bytes_max_length: None,
            utf16_min_length: None,
            utf16_max_length: None,
            graphemes_min_length: None,
            graphemes_max_length: None,
        }
    }

    pub(super) fn parse_bound(&mut self, option: &Meta) -> Result<()> {
        let label = length_bound_label(option)?;
        if label.contains('_')
            && label != "min_length"
            && label != "max_length"
            && self.target != "string"
        {
            let message = format!(
                "validate `{}` does not support length mode `{label}`; use `min_length`/`max_length`",
                self.rule
            );
            return Err(unsupported(option.path(), &message));
        }
        let slot = match label {
            "min_length" => &mut self.min_length,
            "bytes_min_length" => &mut self.bytes_min_length,
            "bytes_max_length" => &mut self.bytes_max_length,
            "utf16_min_length" => &mut self.utf16_min_length,
            "utf16_max_length" => &mut self.utf16_max_length,
            "graphemes_min_length" => &mut self.graphemes_min_length,
            "graphemes_max_length" => &mut self.graphemes_max_length,
            _ => &mut self.max_length,
        };
        parse_length_bound(option, slot, self.rule, label)
    }

    fn is_empty(&self) -> bool {
        self.min_length.is_none()
            && self.max_length.is_none()
            && self.bytes_min_length.is_none()
            && self.bytes_max_length.is_none()
            && self.utf16_min_length.is_none()
            && self.utf16_max_length.is_none()
            && self.graphemes_min_length.is_none()
            && self.graphemes_max_length.is_none()
    }
}

impl RuleState for LengthState {
    fn parse(&mut self, option: &Meta) -> Result<()> {
        let example = format!("{}(min_length = ..., max_length = ...)", self.rule);
        let needs = format!(
            "validate option `{}` needs at least one of `min_length`/`max_length`",
            self.rule
        );
        parse_bound_list(
            option,
            self.rule,
            &example,
            !self.is_empty(),
            &needs,
            |bound| self.parse_bound(bound),
        )
    }

    fn option_span(&self, option: &str) -> Option<Expr> {
        (option == self.rule)
            .then(|| {
                self.min_length
                    .clone()
                    .or_else(|| self.max_length.clone())
                    .or_else(|| self.bytes_min_length.clone())
                    .or_else(|| self.bytes_max_length.clone())
                    .or_else(|| self.utf16_min_length.clone())
                    .or_else(|| self.utf16_max_length.clone())
                    .or_else(|| self.graphemes_min_length.clone())
                    .or_else(|| self.graphemes_max_length.clone())
            })
            .flatten()
    }

    fn check_bounds(&self) -> Result<()> {
        check_length_ordering(self, self.rule)
    }

    fn generate(&self, ctx: &GenCtx) -> Vec<TokenStream> {
        let target = Ident::new(self.target, ctx.ident.span());
        let config = ctx.config;
        let canonical = ctx.canonical;
        let access = &ctx.access;
        let modes: [(&str, &Option<Expr>, &Option<Expr>); 4] = [
            ("", &self.min_length, &self.max_length),
            ("_bytes", &self.bytes_min_length, &self.bytes_max_length),
            ("_utf16", &self.utf16_min_length, &self.utf16_max_length),
            (
                "_graphemes",
                &self.graphemes_min_length,
                &self.graphemes_max_length,
            ),
        ];
        let mut out = Vec::new();
        for (suffix, min, max) in modes {
            let min_fn = Ident::new(&format!("check_min_length{suffix}"), ctx.ident.span());
            let max_fn = Ident::new(&format!("check_max_length{suffix}"), ctx.ident.span());
            if let Some(min_length) = min {
                out.push(quote!(
                    #config::types::#target::#min_fn(#access, #min_length, #canonical)?;
                ));
            }
            if let Some(max_length) = max {
                out.push(quote!(
                    #config::types::#target::#max_fn(#access, #max_length, #canonical)?;
                ));
            }
        }
        out
    }
}

pub(super) fn bound_label(option: &Meta, rule: &str) -> Result<&'static str> {
    match option
        .path()
        .get_ident()
        .map(|ident| ident.to_string())
        .as_deref()
    {
        Some("min") => Ok("min"),
        Some("max") => Ok("max"),
        _ => {
            let message = format!("unknown `{rule}` bound; use `min` or `max`");
            Err(unsupported(option.path(), &message))
        }
    }
}

pub(super) fn length_bound_label(option: &Meta) -> Result<&'static str> {
    match option
        .path()
        .get_ident()
        .map(|ident| ident.to_string())
        .as_deref()
    {
        Some("min_length") => Ok("min_length"),
        Some("max_length") => Ok("max_length"),
        Some("bytes_min_length") => Ok("bytes_min_length"),
        Some("bytes_max_length") => Ok("bytes_max_length"),
        Some("utf16_min_length") => Ok("utf16_min_length"),
        Some("utf16_max_length") => Ok("utf16_max_length"),
        Some("graphemes_min_length") => Ok("graphemes_min_length"),
        Some("graphemes_max_length") => Ok("graphemes_max_length"),
        _ => Err(unsupported(
            option.path(),
            "unknown length bound; use `min_length`, `max_length`, `bytes_min_length`, `bytes_max_length`, `utf16_min_length`, `utf16_max_length`, `graphemes_min_length`, or `graphemes_max_length`",
        )),
    }
}

/// Shared template for bound-list parsing: duplicate-rule
/// guard, list extraction, emptiness check, then per-bound
/// parsing via the caller's `parse_bound`.
fn parse_bound_list(
    option: &Meta,
    rule: &str,
    example: &str,
    any_present: bool,
    needs: &str,
    mut parse_bound: impl FnMut(&Meta) -> Result<()>,
) -> Result<()> {
    if any_present {
        let message = format!("duplicate validate option `{rule}`");
        return Err(unsupported(option.path(), &message));
    }
    let bounds = list_options(option, rule, example)?;
    if bounds.is_empty() {
        return Err(unsupported(option, needs));
    }
    for bound in &bounds {
        parse_bound(bound)?;
    }
    Ok(())
}

/// A numeric literal accepted for bounds, with sign applied.
/// Magnitudes beyond `i128` (up to `u128::MAX`) stay exact in
/// the `Uint` arm so `u128` fields keep their full range.
pub(super) enum NumericLit {
    Int(i128),
    Uint(u128),
    Float(f64),
}

fn int_literal(digits: &str, negated: bool) -> Option<NumericLit> {
    // syn folds a leading minus into the literal digits when
    // the value comes through metadata parsing.
    let (digits, negated) = match digits.strip_prefix('-') {
        Some(rest) => (rest, true),
        None => (digits, negated),
    };
    let magnitude: u128 = digits.parse().ok()?;

    if negated {
        if magnitude == (1_u128 << 127) {
            Some(NumericLit::Int(i128::MIN))
        } else if magnitude <= i128::MAX as u128 {
            Some(NumericLit::Int(-(magnitude as i128)))
        } else {
            None
        }
    } else if magnitude <= i128::MAX as u128 {
        Some(NumericLit::Int(magnitude as i128))
    } else {
        Some(NumericLit::Uint(magnitude))
    }
}

pub(super) fn numeric_literal(expr: &Expr) -> Option<NumericLit> {
    match expr {
        Expr::Lit(lit) => match &lit.lit {
            syn::Lit::Int(value) => int_literal(value.base10_digits(), false),
            syn::Lit::Float(value) => value.base10_parse::<f64>().ok().map(NumericLit::Float),
            _ => None,
        },
        Expr::Unary(unary) if matches!(unary.op, syn::UnOp::Neg(_)) => match unary.expr.as_ref() {
            Expr::Lit(lit) => match &lit.lit {
                syn::Lit::Int(value) => int_literal(value.base10_digits(), true),
                syn::Lit::Float(value) => value
                    .base10_parse::<f64>()
                    .ok()
                    .map(|value| NumericLit::Float(-value)),
                _ => None,
            },
            _ => None,
        },
        _ => None,
    }
}

pub(super) fn numeric_greater(min: &NumericLit, max: &NumericLit) -> bool {
    match (min, max) {
        (NumericLit::Int(min), NumericLit::Int(max)) => min > max,
        (NumericLit::Uint(min), NumericLit::Uint(max)) => min > max,
        (NumericLit::Int(min), NumericLit::Uint(max)) => *min >= 0 && (*min as u128) > *max,
        (NumericLit::Uint(min), NumericLit::Int(max)) => *max < 0 || *min > (*max as u128),
        (NumericLit::Float(min), NumericLit::Float(max)) => min > max,
        _ => false,
    }
}

pub(super) fn length_value(expr: &Expr) -> Option<u64> {
    match expr {
        Expr::Lit(lit) => match &lit.lit {
            syn::Lit::Int(value) => value.base10_parse::<u64>().ok(),
            _ => None,
        },
        _ => None,
    }
}

pub(super) fn length_literal(expr: &Expr, message: &str) -> Result<u64> {
    length_value(expr).ok_or_else(|| unsupported(expr, message))
}
