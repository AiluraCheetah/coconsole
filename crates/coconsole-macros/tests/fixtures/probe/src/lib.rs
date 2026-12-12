use proc_macro::TokenStream;
use quote::quote;
use syn::{ItemFn, Result, parse_macro_input};

#[path = "../../../../src/support.rs"]
mod support;

#[proc_macro_attribute]
pub fn probe(args: TokenStream, item: TokenStream) -> TokenStream {
    let function = parse_macro_input!(item as ItemFn);
    expand(args.into(), function)
        .unwrap_or_else(|error| error.into_compile_error())
        .into()
}

fn expand(args: proc_macro2::TokenStream, function: ItemFn) -> Result<proc_macro2::TokenStream> {
    for option in support::parse_options(args)? {
        if !matches!(&option, syn::Meta::Path(path) if path.is_ident("check")) {
            return Err(support::unsupported(&option, "unsupported probe option"));
        }
    }
    let facade = support::facade_path(function.sig.ident.span())?;
    Ok(quote! {
        #function
        const _: fn() = || {
            let _: ::core::option::Option<#facade::__internal::ExecutionMode> = None;
        };
    })
}

#[path = "../../../../src/signature.rs"]
mod signature;

#[proc_macro_attribute]
pub fn signature_probe(args: TokenStream, item: TokenStream) -> TokenStream {
    let expected = parse_macro_input!(args as syn::LitStr);
    let mut function = parse_macro_input!(item as ItemFn);
    let outcome = (|| -> Result<proc_macro2::TokenStream> {
        let analysis = signature::analyze(&function.sig)?;
        let output = match analysis.output {
            signature::Return::ImplicitUnit => "unit".into(),
            signature::Return::Declared(ty) => quote!(#ty).to_string(),
        };
        let parameters = analysis
            .parameters
            .iter()
            .map(|parameter| {
                let signature::Parameter {
                    name,
                    ty,
                    source,
                    marker,
                } = parameter;
                let marker = marker.map_or_else(String::new, |attribute| {
                    let meta = &attribute.meta;
                    quote!(#meta).to_string()
                });
                format!("{name}:{source:?}:{}:{marker}", quote!(#ty))
            })
            .collect::<Vec<_>>()
            .join("|");
        let observed = format!("{:?};{output};{parameters}", analysis.mode);
        if expected.value() != observed {
            return Err(syn::Error::new(
                expected.span(),
                format!("unexpected signature analysis: {observed}"),
            ));
        }
        // Fixture-only markers are removed so Rust type-checks the original handler.
        for input in &mut function.sig.inputs {
            if let syn::FnArg::Typed(input) = input {
                input.attrs.retain(|attr| {
                    !["arg", "flag", "args"]
                        .iter()
                        .any(|name| attr.path().is_ident(name))
                });
            }
        }
        Ok(quote!(#function))
    })();
    outcome
        .unwrap_or_else(|error| error.into_compile_error())
        .into()
}

#[path = "../../../../src/descriptor.rs"]
mod descriptor;

#[proc_macro_attribute]
pub fn descriptor_probe(args: TokenStream, item: TokenStream) -> TokenStream {
    let name = parse_macro_input!(args as syn::Ident);
    let function = parse_macro_input!(item as ItemFn);
    let outcome = (|| -> Result<proc_macro2::TokenStream> {
        let analysis = signature::analyze(&function.sig)?;
        let handler = &function.sig.ident;
        let facade = support::facade_path(handler.span())?;
        let metadata_type = syn::parse_quote!(::coconsole_core::metadata::CommandMetadata<'static>);
        let metadata = syn::parse_quote!({
            use ::coconsole_core::metadata::{
                CommandIdentity, CommandMetadata, CommandName, SchemaVersion,
            };
            let authored = CommandName::new(stringify!(#handler));
            CommandMetadata::new(
                CommandIdentity::new(authored, authored, &[]),
                SchemaVersion::new(1),
                &[],
            )
        });
        let output = match &analysis.output {
            signature::Return::ImplicitUnit => quote!(()),
            signature::Return::Declared(ty) => quote!(#ty),
        };
        let generated = descriptor::emit(
            descriptor::Site {
                name: &name,
                visibility: &function.vis,
                receiver: false,
            },
            &facade,
            &descriptor::DescriptorSpec {
                kind: descriptor::DescriptorKind::Command,
                metadata_type: &metadata_type,
                metadata: &metadata,
                param_types: analysis
                    .parameters
                    .iter()
                    .map(|parameter| parameter.ty)
                    .collect(),
                output,
                invoker_arg: quote!(#handler),
            },
            analysis.mode == signature::Mode::Async,
        );
        Ok(quote!(#function #generated))
    })();
    outcome
        .unwrap_or_else(|error| error.into_compile_error())
        .into()
}
