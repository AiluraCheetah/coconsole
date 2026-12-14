//! `custom` rule: `Validator<Field>` expressions for any
//! field type. State and parsing are inherited from
//! `ExprListState` in `super`; only the generation (method
//! call on the validator value) differs.

use proc_macro2::TokenStream;
use quote::quote_spanned;
use syn::{Expr, Result};

use crate::macro_support::{ExprListState, Family, GenCtx, Rule, RuleState};

pub(crate) struct CustomRule;

impl Rule for CustomRule {
    fn options(&self) -> &'static [&'static str] {
        &["custom"]
    }
    fn families(&self) -> &'static [Family] {
        &[Family::Any]
    }
    fn new_state(&self) -> Box<dyn RuleState> {
        Box::new(ExprListState::new(
            "custom",
            validate_any_expr,
            generate_custom,
            custom_needs_import,
        ))
    }
}

fn validate_any_expr(_expr: &Expr) -> Result<()> {
    Ok(())
}

fn custom_needs_import(exprs: &[Expr], _family: Option<Family>) -> bool {
    !exprs.is_empty()
}

fn generate_custom(ctx: &GenCtx, exprs: &[Expr]) -> Vec<TokenStream> {
    let ident = ctx.ident;
    let canonical = ctx.canonical;
    let config = ctx.config;
    let error = ctx.error;
    let access = &ctx.access;
    exprs
        .iter()
        .map(|validator| {
            // UFCS on purpose: method syntax would resolve an
            // inherent `validate` over the trait implementation
            // and would require the trait in scope at the call
            // site (command-input blocks emit no import).
            quote_spanned!(ident.span() =>
                if let ::std::result::Result::Err(#error) =
                    #config::Validator::validate(&(#validator), #access, #canonical)
                {
                    return ::std::result::Result::Err(#error);
                }
            )
        })
        .collect()
}
