//! Declares globals through the explicit cli composition.

use proc_macro2::TokenStream;
use quote::quote;
use syn::{Expr, FnArg, ItemFn, Meta, Pat, Result};

use crate::support;

/// Expands `#[cli(globals = ...)]` by prepending the globals declaration to the registration function body.
pub(crate) fn expand(args: TokenStream, mut function: ItemFn) -> Result<TokenStream> {
    let options = support::parse_options(args)?;
    let Some(Meta::NameValue(option)) = options.first() else {
        return Err(support::unsupported(
            &function.sig.ident,
            "use #[cli(globals = FlagGroup)]",
        ));
    };
    if options.len() != 1 || !option.path.is_ident("globals") {
        return Err(support::unsupported(
            option,
            "declare exactly one cli globals option",
        ));
    }
    let Expr::Path(group) = &option.value else {
        return Err(support::unsupported(
            &option.value,
            "globals must be a flag group type path",
        ));
    };
    let signature = &function.sig;
    let Some(FnArg::Typed(first)) = signature.inputs.first() else {
        return Err(support::unsupported(
            signature,
            "cli registration needs one Commands parameter",
        ));
    };
    let Pat::Ident(commands) = first.pat.as_ref() else {
        return Err(support::unsupported(
            &first.pat,
            "use a named Commands parameter",
        ));
    };
    if signature.inputs.len() != 1 || signature.asyncness.is_some() {
        return Err(support::unsupported(
            signature,
            "cli registration must be synchronous with one Commands parameter",
        ));
    }
    let facade = support::facade_path(signature.ident.span())?;
    let name = &commands.ident;
    function.block.stmts.insert(
        0,
        syn::parse_quote! {
            #facade::__internal::declare_console_globals(#name, <#group>::GLOBAL_FLAGS);
        },
    );
    Ok(quote!(#function))
}
