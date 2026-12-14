//! `matches` rule: this field must equal a sibling field,
//! written `#[validate(matches = other_field)]` (identifier
//! or string literal). Unlike the archetype states, this
//! rule owns its parse: the target names a sibling, so
//! generation reads `&self.<other>` beside the field access.

use proc_macro2::TokenStream;
use quote::quote_spanned;
use syn::{Expr, Ident, LitStr, Meta, Result};

use crate::macro_support::support::unsupported;
use crate::macro_support::{Family, GenCtx, Rule, RuleState};

pub(crate) struct MatchesRule;

impl Rule for MatchesRule {
    fn options(&self) -> &'static [&'static str] {
        &["matches"]
    }
    fn families(&self) -> &'static [Family] {
        &[Family::Any]
    }
    fn new_state(&self) -> Box<dyn RuleState> {
        Box::new(MatchesState { target: None })
    }
}

struct MatchesState {
    target: Option<(Ident, LitStr)>,
}

impl RuleState for MatchesState {
    fn parse(&mut self, option: &Meta) -> Result<()> {
        if self.target.is_some() {
            return Err(unsupported(
                option.path(),
                "duplicate validate option `matches`",
            ));
        }
        let Meta::NameValue(value) = option else {
            return Err(unsupported(
                option,
                "validate option `matches` needs a sibling field; \
                 write #[validate(matches = other_field)]",
            ));
        };
        let needs = "validate option `matches` needs a sibling field name; \
                     write #[validate(matches = other_field)]";
        let (ident, name) = match &value.value {
            Expr::Lit(lit) => {
                let syn::Lit::Str(text) = &lit.lit else {
                    return Err(unsupported(&value.value, needs));
                };
                let mut ident: Ident = syn::parse_str(&text.value())
                    .map_err(|_error| unsupported(&value.value, needs))?;
                ident.set_span(text.span());
                (ident, text.value())
            }
            Expr::Path(path) if path.path.get_ident().is_some() => {
                let ident = path.path.get_ident().expect("checked above").clone();
                (ident.clone(), ident.to_string())
            }
            other => return Err(unsupported(other, needs)),
        };
        let literal = LitStr::new(&name, ident.span());
        self.target = Some((ident, literal));
        Ok(())
    }

    fn option_span(&self, option: &str) -> Option<Expr> {
        (option == "matches")
            .then(|| {
                self.target.as_ref().map(|(ident, _name)| {
                    Expr::Path(syn::ExprPath {
                        attrs: Vec::new(),
                        qself: None,
                        path: syn::Path::from(ident.clone()),
                    })
                })
            })
            .flatten()
    }

    fn generate(&self, ctx: &GenCtx) -> Vec<TokenStream> {
        let Some((other, other_name)) = &self.target else {
            return Vec::new();
        };
        let config = ctx.config;
        let canonical = ctx.canonical;
        let access = &ctx.access;
        let sibling = (ctx.sibling_access)(other);
        if sibling.optional {
            let sibling_access = &sibling.access;
            return vec![quote_spanned!(ctx.ident.span() =>
                #config::types::matches::check_matches_option(
                    #access,
                    #other_name,
                    (#sibling_access).as_ref(),
                    #canonical,
                )?;
            )];
        }
        let sibling_access = &sibling.access;
        vec![quote_spanned!(ctx.ident.span() =>
            #config::types::matches::check_matches(#access, #other_name, #sibling_access, #canonical)?;
        )]
    }
}
