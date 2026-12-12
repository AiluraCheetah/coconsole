//! Duplicate-activation detection for command handlers.

use syn::Path;

pub(super) fn activates_hook(path: &Path, facade: &Path) -> bool {
    fn is_hook(ident: &syn::Ident) -> bool {
        ident == "before" || ident == "after" || ident == "finally"
    }
    if path.is_ident("before") || path.is_ident("after") || path.is_ident("finally") {
        return true;
    }
    let mut segments = path.segments.iter();
    let Some((namespace, hook)) = segments.next().zip(segments.next()) else {
        return false;
    };
    segments.next().is_none()
        && facade
            .segments
            .last()
            .is_some_and(|alias| alias.ident == namespace.ident)
        && is_hook(&hook.ident)
}

pub(super) fn activates_command(path: &Path, facade: &Path) -> bool {
    if path.is_ident("command") {
        return true;
    }
    let mut segments = path.segments.iter();
    let Some((namespace, command)) = segments.next().zip(segments.next()) else {
        return false;
    };
    segments.next().is_none()
        && facade
            .segments
            .last()
            .is_some_and(|alias| alias.ident == namespace.ident)
        && command.ident == "command"
}
