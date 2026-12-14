//! Generates metadata and typed binders from the same analyzed input list.

use syn::{ItemFn, LitChar, LitStr, Type};

/// One analyzed handler parameter: name, type, and classified kind.
pub(crate) struct Input<'a> {
    name: LitStr,
    ty: &'a Type,
    kind: Kind,
    help: Option<LitStr>,
}

enum Kind {
    Positional,
    Group,
    Flag {
        short: Option<LitChar>,
        aliases: Vec<LitStr>,
        conflicts: Vec<LitStr>,
        requires: Vec<LitStr>,
        default: Option<LitStr>,
        switch: bool,
    },
}

mod bind;
mod collect;

pub(crate) mod adapter;
pub(crate) mod classify;
pub(crate) mod metadata_gen;
pub(crate) mod spellings;

pub(crate) use crate::support::fresh_local;
pub(crate) use adapter::{async_adapter, sync_adapter};
pub(crate) use bind::{
    bind_value, check_group_scope, flag_binder, group_binder, has_group, positional_binder,
};
pub(crate) use classify::{is_bool, option_argument, repeatable_element};
pub(crate) use collect::collect;
pub(crate) use metadata_gen::metadata;
pub(crate) use spellings::{FlagSpellings, flag_spellings, valid_long_flag};

/// Remove the declaration markers (`#[arg]`/`#[flag]`/`#[args]`/`#[globals]`/`#[validate]`/`#[cancellation]`) from a
/// handler function before it is emitted.
pub(crate) fn strip_markers(function: &mut ItemFn) {
    for argument in &mut function.sig.inputs {
        if let syn::FnArg::Typed(argument) = argument {
            argument.attrs.retain(|attr| {
                !(attr.path().is_ident("arg")
                    || attr.path().is_ident("flag")
                    || attr.path().is_ident("args")
                    || attr.path().is_ident("globals")
                    || attr.path().is_ident("validate")
                    || attr.path().is_ident("cancellation"))
            });
        }
    }
}
