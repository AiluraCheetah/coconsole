//! `function` rule: free-function validators
//! (`fn(&Field) -> Result<(), E>`) for any field type.
//! State and parsing are inherited from `ExprListState` in
//! `super`; only path validation and generation differ.

use proc_macro2::TokenStream;
use quote::quote_spanned;
use syn::{Expr, Lit, Result};

use crate::macro_support::support::unsupported;
use crate::macro_support::{ExprListState, Family, GenCtx, Rule, RuleState};

pub(crate) struct FunctionRule;

impl Rule for FunctionRule {
    fn options(&self) -> &'static [&'static str] {
        &["function"]
    }
    fn families(&self) -> &'static [Family] {
        &[Family::Any]
    }
    fn new_state(&self) -> Box<dyn RuleState> {
        Box::new(ExprListState::new(
            "function",
            validate_function_path,
            generate_functions,
            never_import,
        ))
    }
}

fn never_import(_exprs: &[Expr], _family: Option<Family>) -> bool {
    false
}

fn validate_function_path(expr: &Expr) -> Result<()> {
    match expr {
        Expr::Path(_) => Ok(()),
        Expr::Lit(lit) if matches!(lit.lit, Lit::Str(_)) => Err(unsupported(
            expr,
            "validate option `function` needs a function path, not a string; \
             write #[validate(function = checks::my_validator)]",
        )),
        other => Err(unsupported(
            other,
            "validate option `function` needs a function path; \
             write #[validate(function = checks::my_validator)]",
        )),
    }
}

fn generate_functions(ctx: &GenCtx, exprs: &[Expr]) -> Vec<TokenStream> {
    let ident = ctx.ident;
    let canonical = ctx.canonical;
    let config = ctx.config;
    let error = ctx.error;
    let access = &ctx.access;
    exprs
        .iter()
        .map(|function| {
            quote_spanned!(ident.span() =>
                if let ::std::result::Result::Err(#error) = (#function)(#access) {
                    return ::std::result::Result::Err(#config::ValidationError::new(
                        #canonical,
                        ::std::string::ToString::to_string(&#error),
                    ));
                }
            )
        })
        .collect()
}
