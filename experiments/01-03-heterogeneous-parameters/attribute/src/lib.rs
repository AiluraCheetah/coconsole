use proc_macro::TokenStream;
use proc_macro2::TokenStream as Tokens;
use quote::{format_ident, quote};
use syn::{Error, FnArg, ItemFn, Pat, ReturnType, Type, parse_macro_input};

#[proc_macro_attribute]
pub fn handler(args: TokenStream, item: TokenStream) -> TokenStream {
    let decl = parse_macro_input!(item as ItemFn);
    if !args.is_empty() {
        return Error::new_spanned(decl.sig.ident, "unexpected handler arguments")
            .into_compile_error()
            .into();
    }
    expand(decl)
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

fn expand(mut decl: ItemFn) -> syn::Result<Tokens> {
    let sig = &mut decl.sig;
    if !sig.generics.params.is_empty() || sig.generics.where_clause.is_some() {
        return Err(Error::new_spanned(
            &sig.generics,
            "generic handlers are not supported",
        ));
    }
    if sig.asyncness.is_some()
        || sig.unsafety.is_some()
        || sig.constness.is_some()
        || sig.abi.is_some()
        || sig.variadic.is_some()
    {
        return Err(Error::new_spanned(
            sig,
            "expected a safe ordinary synchronous function",
        ));
    }
    let mut index = 0usize;
    let mut args = vec![];
    for param in &mut sig.inputs {
        let FnArg::Typed(param) = param else {
            return Err(Error::new_spanned(
                param,
                "receiver parameters are not supported",
            ));
        };
        let Pat::Ident(pat) = param.pat.as_ref() else {
            return Err(Error::new_spanned(
                &param.pat,
                "expected a plain identifier",
            ));
        };
        let ty = param.ty.as_ref();
        if matches!(ty, Type::Reference(_)) {
            return Err(Error::new_spanned(
                ty,
                "borrowed handler parameters are not supported",
            ));
        }
        let name = pat.ident.to_string();
        let role = match param.attrs.as_slice() {
            [] => "service",
            [attr] if attr.path().is_ident("arg") => "arg",
            [attr] if attr.path().is_ident("flag") => "flag",
            [attr] if attr.path().is_ident("args") => "args",
            _ => {
                return Err(Error::new_spanned(
                    &param.pat,
                    "choose at most one input role",
                ));
            }
        };
        param.attrs.clear();
        args.push(match role {
            "arg" => {
                let position = index;
                index += 1;
                quote! { context.positional::<#ty>(#position)? }
            }
            "flag" => quote! { context.flag::<#ty>(#name)? },
            "args" => quote! { <#ty as crate::ReadGroup>::read(context)? },
            _ => quote! { <#ty as crate::Resolve>::resolve(context)? },
        });
    }
    let handler = sig.ident.clone();
    let adapter = format_ident!("invoke_{}", handler);
    let output = match &sig.output {
        ReturnType::Default => quote!(()),
        ReturnType::Type(_, ty) => quote!(#ty),
    };
    Ok(quote! {
        #decl
        fn #adapter(context: &crate::Context) -> Result<#output, crate::InputError> {
            Ok(#handler(#(#args),*))
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diagnostics_reject_generic_and_borrowed_parameters() {
        for (input, expected) in [
            ("fn bad<T>(#[arg] x: T) {}", "generic handlers"),
            ("fn bad(x: &Service) {}", "borrowed handler parameters"),
            (
                "fn bad(#[arg] #[flag] value: u8) {}",
                "at most one input role",
            ),
        ] {
            let error = expand(syn::parse_str(input).unwrap()).unwrap_err();
            assert!(error.to_string().contains(expected));
        }
    }
}
