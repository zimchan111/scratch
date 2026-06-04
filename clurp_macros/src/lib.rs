use proc_macro::TokenStream;

#[proc_macro_attribute]
pub fn clurp(_attr: TokenStream, item: TokenStream) -> TokenStream {
    clurp_core::clurp_inner(item.into())
        .unwrap_or_else(|e| e.to_compile_error())
        .into()
}