//! Macro-support for the `#[validate(...)]` attribute:
//! parsing its grammar into grouped validators and generating
//! calls to the per-type entry points of the independent
//! `coconsole-validation` crate (re-exported by
//! `coconsole-config` as `types`), so generated code names
//! only the config crate it already resolves.
//!
//! This module is the shared framework: rule registry
//! (mirroring garde's rule set 1:1), dispatch, compatibility
//! enforcement, and generation
//! wrapping. Each rule's descriptor and state live in
//! `rules/` (`int`, `float`, `string`, `collections`,
//! `function`, `custom`); adding a validation kind means
//! adding one module there and one registry line — parse,
//! compatibility, and generation dispatch do not change.

mod generate;
pub mod rules;
pub(crate) mod support;

use proc_macro2::{Span, TokenStream};
use quote::{quote, quote_spanned};
use syn::{Attribute, Expr, Ident, LitStr, Meta, Result, Type};

use self::generate::family_of;
use self::support::{list_options, unsupported};

/// Target-type family a rule can apply to.
#[derive(Clone, Copy, PartialEq)]
pub enum Family {
    Numeric,
    Text,
    Char,
    Bool,
    Collections,
    Any,
}

/// Per-field parsed state for one rule.
pub trait RuleState {
    /// Parses one `#[validate(...)]` option into this state.
    fn parse(&mut self, option: &Meta) -> Result<()>;
    /// Span source of the first value parsed for `option`.
    fn option_span(&self, option: &str) -> Option<Expr>;
    /// Bounds-ordering check performed at parse time.
    fn check_bounds(&self) -> Result<()> {
        Ok(())
    }
    /// Whether generated code needs the `Validator` trait in scope.
    fn needs_validator_import(&self, _family: Option<Family>) -> bool {
        false
    }
    /// Whether this rule checks the field itself even when it
    /// is spelled `Option<T>` (garde `required`): generation
    /// then sees `&self.field` and is not wrapped in `Some`
    /// handling, so `None` fails instead of being skipped.
    fn option_itself(&self) -> bool {
        false
    }
    /// Generated check statements for one field. The framework
    /// wraps each statement in `Some(...)` handling for
    /// `Option` fields; implementations emit for `ctx.access`.
    fn generate(&self, ctx: &GenCtx) -> Vec<TokenStream>;
}

/// A validation rule kind: option names it owns, families it
/// is compatible with, and its per-field state factory.
pub trait Rule: Send + Sync {
    fn options(&self) -> &'static [&'static str];
    fn families(&self) -> &'static [Family];
    fn new_state(&self) -> Box<dyn RuleState>;
}

/// The rule registry, in generation order.
pub static RULES: &[&dyn Rule] = &[
    &rules::int::IntRule,
    &rules::float::FloatRule,
    &rules::string::StringRule,
    &rules::collections::CollectionsRule,
    &rules::string::AsciiRule,
    &rules::string::AlphanumericRule,
    &rules::string::IpRule,
    &rules::string::ContainsRule,
    &rules::string::PrefixRule,
    &rules::string::SuffixRule,
    &rules::string::EmailRule,
    &rules::string::UrlRule,
    &rules::string::CreditCardRule,
    &rules::string::PhoneNumberRule,
    &rules::string::PatternRule,
    &rules::required::RequiredRule,
    &rules::matches::MatchesRule,
    &rules::inner::InnerRule,
    &rules::function::FunctionRule,
    &rules::custom::CustomRule,
];

/// Generation context for one field.
pub struct GenCtx<'a> {
    pub ident: &'a Ident,
    pub canonical: &'a LitStr,
    pub config: &'a syn::Path,
    pub error: &'a Ident,
    pub access: TokenStream,
    /// Resolves a `matches` sibling name to its access token in
    /// the generation context (`&self.<other>` for structs,
    /// `&<local>` for command-handler parameters).
    pub sibling_access: &'a dyn Fn(&Ident) -> TokenStream,
}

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

/// Shared state for repeatable expression options
/// (`function = <path>`, `custom = <expr>`): each rule
/// supplies only its validation and generation functions —
/// NameValue extraction, counting, and span lookup are
/// inherited from here.
pub(super) struct ExprListState {
    option: &'static str,
    validate: fn(&Expr) -> Result<()>,
    generate: fn(&GenCtx, &[Expr]) -> Vec<TokenStream>,
    needs_import: fn(&[Expr], Option<Family>) -> bool,
    exprs: Vec<Expr>,
}

impl ExprListState {
    pub(super) fn new(
        option: &'static str,
        validate: fn(&Expr) -> Result<()>,
        generate: fn(&GenCtx, &[Expr]) -> Vec<TokenStream>,
        needs_import: fn(&[Expr], Option<Family>) -> bool,
    ) -> Self {
        Self {
            option,
            validate,
            generate,
            needs_import,
            exprs: Vec::new(),
        }
    }
}

impl RuleState for ExprListState {
    fn parse(&mut self, option: &Meta) -> Result<()> {
        let Meta::NameValue(value) = option else {
            return Err(unsupported(
                option,
                "validate option needs a value; write #[validate(... = ...)]",
            ));
        };
        (self.validate)(&value.value)?;
        self.exprs.push(value.value.clone());
        Ok(())
    }

    fn option_span(&self, option: &str) -> Option<Expr> {
        (option == self.option)
            .then(|| self.exprs.first().cloned())
            .flatten()
    }

    fn needs_validator_import(&self, family: Option<Family>) -> bool {
        (self.needs_import)(&self.exprs, family)
    }

    fn generate(&self, ctx: &GenCtx) -> Vec<TokenStream> {
        (self.generate)(ctx, &self.exprs)
    }
}

/// Shared state for flag rules (`ascii`, `alphanumeric`,
/// `ip`): one bare option name, generating a call to the
/// named `types::string` entry point.
pub(super) struct FlagState {
    rule: &'static str,
    target_fn: &'static str,
    present: bool,
    span: Option<Span>,
}

impl FlagState {
    pub(super) fn new(rule: &'static str, target_fn: &'static str) -> Self {
        Self {
            rule,
            target_fn,
            present: false,
            span: None,
        }
    }
}

impl RuleState for FlagState {
    fn parse(&mut self, option: &Meta) -> Result<()> {
        if self.present {
            let message = format!("duplicate validate option `{}`", self.rule);
            return Err(unsupported(option.path(), &message));
        }
        if !matches!(option, Meta::Path(_)) {
            let message = format!(
                "validate option `{}` takes no arguments; write #[validate({})]",
                self.rule, self.rule
            );
            return Err(unsupported(option, &message));
        }
        self.present = true;
        self.span = option.path().get_ident().map(|ident| ident.span());
        Ok(())
    }

    fn option_span(&self, option: &str) -> Option<Expr> {
        if option != self.rule {
            return None;
        }
        self.span.map(|span| {
            Expr::Path(syn::ExprPath {
                attrs: Vec::new(),
                qself: None,
                path: syn::Path::from(Ident::new(self.rule, span)),
            })
        })
    }

    fn option_itself(&self) -> bool {
        self.target_fn == "check_required"
    }

    fn generate(&self, ctx: &GenCtx) -> Vec<TokenStream> {
        if !self.present {
            return Vec::new();
        }
        let target_fn = Ident::new(self.target_fn, ctx.ident.span());
        let config = ctx.config;
        let canonical = ctx.canonical;
        let access = &ctx.access;
        if self.target_fn == "check_required" {
            return vec![quote!(#config::types::required::check_required(#access, #canonical)?;)];
        }
        vec![quote!(#config::types::string::#target_fn(#access, #canonical)?;)]
    }
}

/// Shared state for literal-pattern rules (`contains`,
/// `prefix`, `suffix`): one string-literal pattern parsed
/// from the rule's parenthesized argument.
pub(super) struct PatternState {
    rule: &'static str,
    target_fn: &'static str,
    pattern: Option<LitStr>,
}

impl PatternState {
    pub(super) fn new(rule: &'static str, target_fn: &'static str) -> Self {
        Self {
            rule,
            target_fn,
            pattern: None,
        }
    }
}

impl RuleState for PatternState {
    fn parse(&mut self, option: &Meta) -> Result<()> {
        if self.pattern.is_some() {
            let message = format!("duplicate validate option `{}`", self.rule);
            return Err(unsupported(option.path(), &message));
        }
        let Meta::List(list) = option else {
            let message = format!(
                "validate option `{}` needs a string literal pattern; write #[validate({}(\"…\"))]",
                self.rule, self.rule
            );
            return Err(unsupported(option, &message));
        };
        self.pattern = Some(syn::parse2(list.tokens.clone())?);
        Ok(())
    }

    fn option_span(&self, option: &str) -> Option<Expr> {
        if option != self.rule {
            return None;
        }
        self.pattern.clone().map(|pattern| {
            Expr::Lit(syn::ExprLit {
                attrs: Vec::new(),
                lit: syn::Lit::Str(pattern),
            })
        })
    }

    fn generate(&self, ctx: &GenCtx) -> Vec<TokenStream> {
        let Some(pattern) = &self.pattern else {
            return Vec::new();
        };
        let target_fn = Ident::new(self.target_fn, ctx.ident.span());
        let config = ctx.config;
        let canonical = ctx.canonical;
        let access = &ctx.access;
        vec![quote!(#config::types::string::#target_fn(#access, #pattern, #canonical)?;)]
    }
}

/// All validators declared on one field, as boxed per-rule
/// states aligned with [`RULES`].
pub struct Validators {
    states: Vec<Option<Box<dyn RuleState>>>,
}

impl Default for Validators {
    fn default() -> Self {
        Self::new()
    }
}

impl Validators {
    pub fn new() -> Self {
        Self {
            states: RULES.iter().map(|_| None).collect(),
        }
    }

    fn unknown_message() -> String {
        let options: Vec<String> = RULES
            .iter()
            .flat_map(|rule| rule.options().iter().map(|option| format!("`{option}`")))
            .collect();
        let listed = match options.split_last() {
            Some((last, [])) => format!("`{last}`"),
            Some((last, head)) => format!("{}, or {last}", head.join(", ")),
            None => String::new(),
        };
        format!("unknown validate option; use {listed}")
    }

    /// Dispatches one `#[validate(...)]` option to its rule.
    pub fn apply(&mut self, option: &Meta) -> Result<()> {
        let name = option.path();
        let Some(key) = name.get_ident().map(|ident| ident.to_string()) else {
            let message = Self::unknown_message();
            return Err(unsupported(name, &message));
        };
        for (index, rule) in RULES.iter().enumerate() {
            if rule.options().contains(&key.as_str()) {
                let state = self.states[index].get_or_insert_with(|| rule.new_state());
                return state.parse(option);
            }
        }
        let message = Self::unknown_message();
        Err(unsupported(name, &message))
    }

    /// Bounds-ordering checks for every declared rule.
    pub fn check_bounds(&self) -> Result<()> {
        for state in self.states.iter().flatten() {
            state.check_bounds()?;
        }
        Ok(())
    }

    /// Rejects declared validators incompatible with the
    /// field's spelled subtype, listing only the compatible
    /// options for that family. Unknown/alias types pass
    /// through to compiler inference.
    pub fn check_compatibility(&self, ty: &Type) -> Result<()> {
        let Some(family) = family_of(ty) else {
            return Ok(());
        };
        for (index, rule) in RULES.iter().enumerate() {
            let Some(state) = &self.states[index] else {
                continue;
            };
            if rule.families().contains(&Family::Any) || rule.families().contains(&family) {
                continue;
            }
            for option in rule.options() {
                if let Some(span) = state.option_span(option) {
                    let message = format!(
                        "validate option `{option}` is incompatible with this field type; compatible validators: {}",
                        compatible_options(family)
                    );
                    return Err(unsupported(&span, &message));
                }
            }
        }
        Ok(())
    }

    /// Whether generated code needs the `Validator` trait imported.
    pub fn needs_validator_import(&self, ty: &Type) -> bool {
        let family = family_of(ty);
        self.states
            .iter()
            .flatten()
            .any(|state| state.needs_validator_import(family))
    }

    /// Generated check statements for one field, in registry
    /// order, wrapped for `Option` fields when spelled so.
    /// Access is through `self` (the `Config` shape).
    pub fn generate_for_field(
        &self,
        ident: &Ident,
        ty: &Type,
        canonical: &LitStr,
        config: &syn::Path,
        value: &Ident,
        error: &Ident,
    ) -> Vec<TokenStream> {
        let access = quote!(&self.#ident);
        let sibling = |other: &Ident| quote!(&self.#other);
        self.generate_for_binding(
            ident, ty, canonical, config, value, error, &access, &access, &sibling,
        )
    }

    /// Generated check statements for one field in an arbitrary
    /// binding context: `access` reads the field value,
    /// `option_source` reads the spelled `Option` itself (for
    /// `Some` wrapping and `required`), and `sibling_access`
    /// resolves `matches` targets. `config` is the path prefix
    /// for entry-point calls (`<config>::types::...`).
    #[expect(
        clippy::too_many_arguments,
        reason = "mirrors the generation context shape"
    )]
    pub fn generate_for_binding(
        &self,
        ident: &Ident,
        ty: &Type,
        canonical: &LitStr,
        config: &syn::Path,
        value: &Ident,
        error: &Ident,
        access: &TokenStream,
        option_source: &TokenStream,
        sibling_access: &dyn Fn(&Ident) -> TokenStream,
    ) -> Vec<TokenStream> {
        let is_option = self::generate::is_option_type(ty);
        let mut out = Vec::new();
        for state in self.states.iter().flatten() {
            let scoped = is_option && !state.option_itself();
            let ctx_access = if state.option_itself() && is_option {
                option_source.clone()
            } else if scoped {
                quote!(#value)
            } else {
                access.clone()
            };
            let ctx = GenCtx {
                ident,
                canonical,
                config,
                error,
                access: ctx_access,
                sibling_access,
            };
            for call in state.generate(&ctx) {
                out.push(if scoped {
                    quote_spanned!(ident.span() =>
                        if let ::std::option::Option::Some(#value) = #option_source {
                            #call
                        }
                    )
                } else {
                    call
                });
            }
        }
        out
    }

    /// Whether no rule was declared (no generation needed).
    pub(crate) fn is_empty(&self) -> bool {
        self.states.iter().all(|state| state.is_none())
    }
}

fn compatible_options(family: Family) -> String {
    RULES
        .iter()
        .filter(|rule| rule.families().contains(&Family::Any) || rule.families().contains(&family))
        .flat_map(|rule| rule.options().iter().map(|option| format!("`{option}`")))
        .collect::<Vec<_>>()
        .join(", ")
}

/// A numeric literal accepted for bounds, with sign applied.
pub(super) enum NumericLit {
    Int(i128),
    Float(f64),
}

pub(super) fn numeric_literal(expr: &Expr) -> Option<NumericLit> {
    match expr {
        Expr::Lit(lit) => match &lit.lit {
            syn::Lit::Int(value) => value.base10_parse::<i128>().ok().map(NumericLit::Int),
            syn::Lit::Float(value) => value.base10_parse::<f64>().ok().map(NumericLit::Float),
            _ => None,
        },
        Expr::Unary(unary) if matches!(unary.op, syn::UnOp::Neg(_)) => {
            match numeric_literal(&unary.expr) {
                Some(NumericLit::Int(value)) => Some(NumericLit::Int(-value)),
                Some(NumericLit::Float(value)) => Some(NumericLit::Float(-value)),
                None => None,
            }
        }
        _ => None,
    }
}

pub(super) fn numeric_greater(min: &NumericLit, max: &NumericLit) -> bool {
    match (min, max) {
        (NumericLit::Int(min), NumericLit::Int(max)) => min > max,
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

/// Parses the single `#[validate(...)]` attribute (when present)
/// from `attrs` for a field/parameter of type `ty`, applying the
/// same duplicate/empty/bounds/compatibility rules the `Config`
/// derive enforces. Shared by `Args` fields and `#[command]`
/// parameters; the `Config` derive keeps its combined parser.
pub(crate) fn parse_validate_attribute(attrs: &[Attribute], ty: &Type) -> Result<Validators> {
    let mut validators = Validators::new();
    let mut seen = false;
    for attr in attrs.iter().filter(|attr| attr.path().is_ident("validate")) {
        if seen {
            return Err(unsupported(
                &attr.meta,
                "duplicate #[validate] attribute; keep only one",
            ));
        }
        seen = true;
        let Meta::List(list) = &attr.meta else {
            return Err(unsupported(
                &attr.meta,
                "validate attribute needs an option; use #[validate(...)]",
            ));
        };
        let parsed = crate::support::parse_options(list.tokens.clone())?;
        if parsed.is_empty() {
            return Err(unsupported(
                &attr.meta,
                "validate attribute needs an option; use #[validate(...)]",
            ));
        }
        for option in &parsed {
            validators.apply(option)?;
        }
    }
    validators.check_bounds()?;
    validators.check_compatibility(ty)?;
    Ok(validators)
}

/// Wraps generated validation statements in the command-input
/// error shape: failures become `CommandError::invalid_usage`
/// (exit 2) naming only the field and rule message, before the
/// handler runs. The statements run in a closure returning the
/// validation crate's error type so their `?` calls keep the
/// generation shape the `Config` derive uses.
pub(crate) fn command_validation_block(
    statements: Vec<TokenStream>,
    validation: &syn::Path,
    facade: &syn::Path,
) -> TokenStream {
    quote! {
        match (|| -> ::core::result::Result<(), #validation::ValidationError> {
            #(#statements)*
            ::core::result::Result::Ok(())
        })() {
            ::core::result::Result::Ok(()) => {}
            ::core::result::Result::Err(error) => {
                return ::core::result::Result::Err(
                    #facade::__internal::CommandError::invalid_usage(error.to_string()),
                );
            }
        }
    }
}
