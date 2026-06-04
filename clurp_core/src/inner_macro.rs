use super::*;
use proc_macro2::TokenStream as TokenStream2;
use quote::{ToTokens, format_ident, quote};
use syn::{Error as synError, Pat, parse2};

pub fn clurp_inner(item: TokenStream2) -> syn::Result<TokenStream2> {
    let input = parse2::<syn::ItemFn>(item.clone())?;

    if input.sig.generics.params.len() > 0 {
        // todo test
        return Err(synError::new_spanned(
            &input.sig.generics.params,
            "Generic functions are not supported",
        ));
    }

    let return_type = match input.sig.output {
        syn::ReturnType::Default => quote! { () },
        syn::ReturnType::Type(_, ty) => quote! { #ty },
    };

    let fn_ident = &input.sig.ident;
    let fn_name = input.sig.ident.to_string();

    let mut parameters = vec![];
    let mut handler_decls = vec![];
    let mut handler_match_arms = vec![];
    let mut handler_unwraps = vec![];

    for (idx, param) in input.sig.inputs.iter().enumerate() {
        match param {
            syn::FnArg::Receiver(r) => {
                // todo test spanned compile error
                return Err(synError::new_spanned(
                    r,
                    "Methods with self parameter are not supported",
                ));
            }
            syn::FnArg::Typed(pat_type) => {
                let ident = if let Pat::Ident(ident) = &*pat_type.pat {
                    ident
                } else {
                    return Err(synError::new_spanned(
                        pat_type,
                        "Only ident type patterns (x : i32) are supported",
                    ));
                };
                let (clurp_param_kind, underlying_type) = get_parameter_kind(&pat_type.ty)?;
                let underlying_type_lit = &underlying_type.to_token_stream().to_string();
                let name = ident.ident.to_string();
                let kind = to_token(&clurp_param_kind);
                let tokens = quote! {
                    ::clurp::ClurpFunctionParameter {
                        idx: #idx, // todo
                        name: #name,
                        ty: #underlying_type_lit,
                        kind: #kind,
                    }
                };
                parameters.push(tokens);

                // todo these decl are not right, will collide with my other params
                let handler_decl = match clurp_param_kind {
                    ClurpParameterKind::Bool | ClurpParameterKind::OptionBool => {
                        quote! {
                            let mut #ident : Option<bool> = ::core::option::Option::None;
                        }
                    }
                    ClurpParameterKind::Variadic => {
                        quote! {
                            let mut #ident : Vec<#underlying_type> = ::std::vec::Vec::new();
                        }
                    }
                    _ => {
                        quote! {
                            let mut #ident : Option<#underlying_type> = ::core::option::Option::None;
                        }
                    }
                };
                handler_decls.push(handler_decl);

                let handler_binding = match clurp_param_kind {
                    ClurpParameterKind::Bool | ClurpParameterKind::OptionBool => {
                        quote! {
                             ::clurp::ParameterBinding::Flag(param, value) if param.name == #name => {
                                // let value = value;
                                #ident = Some(value);
                             }
                        }
                    }
                    ClurpParameterKind::Variadic => {
                        quote! {
                            ::clurp::ParameterBinding::Parseable(param, value) if param.name == #name => {
                                let value = value.parse::<#underlying_type>().map_err(|_| ::clurp::Error::DispatchError(::clurp::ClurpDispatchError::ArgumentParseError))?;
                                #ident.push(value);
                            }
                        }
                    }
                    _ => {
                        quote! {
                            ::clurp::ParameterBinding::Parseable(param, value) if param.name == #name => {
                                let value = value.parse::<#underlying_type>().map_err(|_| ::clurp::Error::DispatchError(::clurp::ClurpDispatchError::ArgumentParseError))?;
                                #ident = Some(value);
                            }
                        }
                    }
                };
                handler_match_arms.push(handler_binding);

                let handler_unwrap = match clurp_param_kind {
                    ClurpParameterKind::Bool => {
                        quote! { #ident.unwrap_or(false) }
                    }
                    ClurpParameterKind::OptionBool => {
                        quote! { #ident }
                    }
                    ClurpParameterKind::Named => {
                        quote! { #ident }
                    }
                    ClurpParameterKind::Variadic => {
                        quote! { #ident }
                    }
                    ClurpParameterKind::Positional => {
                        quote! { #ident.ok_or(::clurp::Error::DispatchError(::clurp::ClurpDispatchError::MissingPositional{ parameter_name: #name.to_string() }))? }
                    }
                };
                handler_unwraps.push(handler_unwrap);
            }
        }
    }

    let handler = quote! {
       fn handler(argv: &[String]) -> ::clurp::ClurpResult {
            #(#handler_decls)*
            for binding in ::clurp::argv_to_params(argv, &PARAMETERS) {
                match binding {
                    #(#handler_match_arms)*
                    ::clurp::ParameterBinding::ErrorUnknownPositional(option_name) => {
                        return Err(::clurp::Error::DispatchError(::clurp::ClurpDispatchError::UnknownPositional(option_name.to_string())));
                    }
                    ::clurp::ParameterBinding::ErrorUnknownOption(arg) => {
                        return Err(::clurp::Error::DispatchError(::clurp::ClurpDispatchError::UnknownOption(arg.to_string())));
                    }
                    _ => {}
                }
            }
            let ret = super::#fn_ident(#(#handler_unwraps),*);
            <#return_type as ::clurp::IntoClurpResult>::into_clurp_result(ret)
       }
    };

    let module_path = format_ident!("__CLURP_MODULE_PATH_{}", input.sig.ident);

    let mod_name = quote::format_ident!("__clurp_{}", input.sig.ident);
    let parameters_len = parameters.len();

    let ret = quote! {
        #item

        #[doc(hidden)]
        #[allow(non_upper_case_globals, unused)]
        const #module_path : &str = module_path!();

        #[doc(hidden)]
        #[allow(non_upper_case_globals, unused)]
        mod #mod_name {
            use super::*;

            #handler

            const PARAMETERS: [::clurp::ClurpFunctionParameter; #parameters_len] = [ #(#parameters),* ];

            const COMMAND : ::clurp::ClurpCommand = ::clurp::ClurpCommand {
                name: #fn_name,
                parameters: &PARAMETERS,
                module_path: super::#module_path,
                file: file!(),
                line: line!(),
                handler: handler,
            };

            ::clurp::inventory::submit!(COMMAND);
        }
    };
    Ok(ret)
}
