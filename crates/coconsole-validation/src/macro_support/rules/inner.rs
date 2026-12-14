//! `inner` rule: `Validator<Elem>` expressions applied to
//! every element of a `Vec`/array field. State and parsing
//! are inherited from `ExprListState` in `super`; only the
//! generation (per-element via `types::inner::check_inner`)
//! differs from `custom`.

use proc_macro2::TokenStream;
use quote::quote;
use syn::{Expr, Result};

use crate::macro_support::{ExprListState, Family, GenCtx, Rule, RuleState};

pub(crate) struct InnerRule;

impl Rule for InnerRule {
    fn options(&self) -> &'static [&'static str] {
        &["inner"]
    }
    fn families(&self) -> &'static [Family] {
        &[Family::Any]
    }
    fn new_state(&self) -> Box<dyn RuleState> {
        Box::new(ExprListState::new(
            "inner",
            validate_any_expr,
            generate_inner,
            inner_needs_import,
        ))
    }
}

fn validate_any_expr(_expr: &Expr) -> Result<()> {
    Ok(())
}

fn inner_needs_import(exprs: &[Expr], _family: Option<Family>) -> bool {
    !exprs.is_empty()
}

fn generate_inner(ctx: &GenCtx, exprs: &[Expr]) -> Vec<TokenStream> {
    let config = ctx.config;
    let canonical = ctx.canonical;
    let access = &ctx.access;
    exprs
        .iter()
        .map(|validator| {
            quote!(#config::types::inner::check_inner(#access, &(#validator), #canonical)?;)
        })
        .collect()
}
