//! Macro-support for the `#[validate(...)]` attribute:
//! parsing its grammar into grouped validators and generating
//! calls to this crate's per-type entry points (reached
//! through `coconsole-config`'s `types` re-export on config
//! fields, or the consumer's own `coconsole-validation`
//! dependency on command inputs). Behind the off-by-default
//! `macro-support` feature so runtime consumers of this
//! crate never compile syn/quote; `coconsole-macros` enables
//! the feature and delegates here, keeping all validation
//! logic in its own crate — applications that never declare
//! validation resolve no validation code beyond the derive.
//!
//! This module is the shared framework: rule registry
//! (mirroring garde's rule set 1:1), dispatch, compatibility
//! enforcement, and generation. Each rule's descriptor and
//! state live in `rules/` (`int`, `float`, `string`,
//! `collections`, `function`, `custom`); adding a validation
//! kind means adding one module there and one registry line
//! — parse, compatibility, and generation dispatch do not
//! change.

mod bounds;
mod generate;
pub mod rules;
mod states;
pub(crate) mod support;

use proc_macro2::TokenStream;
use quote::{quote, quote_spanned};
use syn::{Attribute, Expr, Ident, LitStr, Meta, Result, Type};

use self::generate::family_of;
use self::support::unsupported;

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

/// A resolved `matches` sibling: the access token for its
/// value plus whether it is spelled `Option<T>`.
pub struct SiblingAccess {
    pub access: TokenStream,
    pub optional: bool,
}

/// Whether `ty` spells `Option<T>` (the structural fact
/// generation needs for `Some` wrapping and sibling shape).
pub fn is_option_type(ty: &Type) -> bool {
    self::generate::is_option_type(ty)
}

/// Generation context for one field.
pub struct GenCtx<'a> {
    pub ident: &'a Ident,
    pub canonical: &'a LitStr,
    pub config: &'a syn::Path,
    pub error: &'a Ident,
    pub access: TokenStream,
    /// Resolves a `matches` sibling name to its access in the
    /// generation context (`&self.<other>` for structs,
    /// `&<local>` for command-handler parameters), flagging
    /// siblings spelled `Option<T>` so generation compares
    /// through `check_matches_option` instead of mismatched
    /// operand shapes.
    pub sibling_access: &'a dyn Fn(&Ident) -> SiblingAccess,
}

use self::bounds::{BoundsState, LengthState};
use self::states::{ExprListState, FlagState, PatternState};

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
        let sibling = |other: &Ident| SiblingAccess {
            access: quote!(&self.#other),
            optional: false,
        };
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
        sibling_access: &dyn Fn(&Ident) -> SiblingAccess,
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
    pub fn is_empty(&self) -> bool {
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

/// Parses the single `#[validate(...)]` attribute (when present)
/// from `attrs` for a field/parameter of type `ty`, applying the
/// same duplicate/empty/bounds/compatibility rules the `Config`
/// derive enforces. Shared by `Args` fields and `#[command]`
/// parameters; the `Config` derive keeps its combined parser.
pub fn parse_validate_attribute(attrs: &[Attribute], ty: &Type) -> Result<Validators> {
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
        let parsed = self::support::parse_options(list.tokens.clone())?;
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
pub fn command_validation_block(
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
