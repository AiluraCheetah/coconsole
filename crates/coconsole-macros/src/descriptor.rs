//! Generates a typed declaration at the handler's original lexical depth.

use proc_macro2::TokenStream;
use quote::{quote, quote_spanned};
use syn::{Expr, Ident, Path, Type, Visibility};

use crate::signature::{Analysis, Mode, Return};

pub(crate) struct Site<'a> {
    pub(crate) name: &'a Ident,
    pub(crate) visibility: &'a Visibility,
    pub(crate) receiver: bool,
}

/// Emits a sibling, leaving the original function and its lexical paths alone.
///
/// The caller supplies the name and already resolved metadata. This helper
/// does not select public names, interpret marker options or define registration.
pub(crate) fn emit(
    site: Site<'_>,
    handler: &Ident,
    analysis: &Analysis<'_>,
    facade: &Path,
    metadata_type: &Type,
    metadata: &Expr,
) -> TokenStream {
    let Site {
        name,
        visibility,
        receiver,
    } = site;
    let receiver = receiver.then(|| quote!(&self));
    let arguments = analysis.parameters.iter().map(|parameter| parameter.ty);
    let output = match analysis.output {
        Return::ImplicitUnit => quote!(()),
        Return::Declared(ty) => quote!(#ty),
    };
    let (command, invoker, callable) = match analysis.mode {
        Mode::Sync => (
            quote!(SyncCommand),
            quote!(SyncInvoker),
            quote!(::core::ops::Fn),
        ),
        Mode::Async => (
            quote!(AsyncCommand),
            quote!(AsyncInvoker),
            quote!(::core::ops::AsyncFn),
        ),
    };

    // The identifier's input span is preserved for the compiler's
    // duplicate-name diagnostic. The output and argument tokens keep their
    // original spans.
    quote_spanned! {name.span()=>
        #visibility const fn #name(#receiver) -> #facade::__internal::#command<
            #metadata_type,
            impl #callable(#(#arguments),*) -> #output + ::core::marker::Copy,
        > {
            #facade::__internal::#command::new(
                #facade::__internal::CommandDeclaration::new(const { #metadata }),
                #facade::__internal::#invoker::new(#handler),
            )
        }
    }
}
