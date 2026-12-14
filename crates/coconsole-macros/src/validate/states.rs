//! Shared archetype states for the non-bounds rules:
//! repeatable expression lists (`function`/`custom`/`inner`),
//! bare flags (`ascii`, `email`, `required`, ...), and
//! literal-pattern rules (`contains`, `prefix`, `suffix`,
//! `pattern`). Each archetype implements `RuleState` once;
//! rule modules supply only their descriptor and, where the
//! template differs, their generation function.

use proc_macro2::{Span, TokenStream};
use quote::quote;
use syn::{Expr, Ident, LitStr, Meta, Result};

use super::support::unsupported;
use super::{Family, GenCtx, RuleState};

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
