use proc_macro::TokenStream;
use proc_macro2::Span;
use quote::{format_ident, quote, quote_spanned};
use syn::parse::{Parse, ParseStream};
use syn::punctuated::Punctuated;
use syn::{
    parse_macro_input, Attribute, Error, FnArg, Ident, ItemFn, Lit, LitChar, LitStr, Meta,
    Pat, ReturnType, Token, Type, TypePath,
};

#[proc_macro_attribute]
pub fn clurp(attr: TokenStream, item: TokenStream) -> TokenStream {
    expand_entrypoint(MacroFlavor::Strict, attr, item)
}

#[proc_macro_attribute]
pub fn clurpflex(attr: TokenStream, item: TokenStream) -> TokenStream {
    expand_entrypoint(MacroFlavor::Flexible, attr, item)
}

fn expand_entrypoint(flavor: MacroFlavor, attr: TokenStream, item: TokenStream) -> TokenStream {
    let attr = parse_macro_input!(attr as MetaList);
    let mut item_fn = parse_macro_input!(item as ItemFn);

    match expand_clurp(flavor, attr, &mut item_fn) {
        Ok(tokens) => tokens.into(),
        Err(err) => err.to_compile_error().into(),
    }
}

fn expand_clurp(
    flavor: MacroFlavor,
    attr: MetaList,
    item_fn: &mut ItemFn,
) -> syn::Result<proc_macro2::TokenStream> {
    let command = CommandModel::from_parts(flavor, attr, item_fn)?;

    strip_arg_attributes(item_fn);

    let fn_ident = &item_fn.sig.ident;
    let trampoline_ident = format_ident!("__clurp_invoke_{}", fn_ident);
    let args_ident = format_ident!("__CLURP_ARGS_{}", fn_ident);
    let path_ident = format_ident!("__CLURP_PATH_{}", fn_ident);
    let aliases_ident = format_ident!("__CLURP_ALIASES_{}", fn_ident);

    let arg_specs = command.args.iter().map(ArgModel::to_tokens).collect::<Vec<_>>();
    let command_path = command
        .command_path
        .iter()
        .map(|segment| LitStr::new(segment, Span::call_site()))
        .collect::<Vec<_>>();
    let aliases = command
        .aliases
        .iter()
        .map(|alias| LitStr::new(alias, Span::call_site()))
        .collect::<Vec<_>>();
    let fn_span = fn_ident.span();
    let source_file = quote_spanned!(fn_span=> file!());
    let source_module_path = quote_spanned!(fn_span=> module_path!());
    let source_line = quote_spanned!(fn_span=> line!());
    let command_mode = command.mode.mode_tokens();
    let hidden = command.hidden;
    let help = option_lit_str(command.about.as_deref());
    let long_help = option_lit_str(command.long_about.as_deref());
    let deprecated = option_lit_str(command.deprecated.as_deref());

    let extractors = command.args.iter().map(ArgModel::extractor_tokens).collect::<Vec<_>>();
    let call_args = command.args.iter().map(|arg| &arg.ident).collect::<Vec<_>>();

    Ok(quote! {
        #item_fn

        #[doc(hidden)]
        #[allow(non_upper_case_globals)]
        const #args_ident: &[::clurp::ArgSpec] = &[
            #(#arg_specs),*
        ];

        #[doc(hidden)]
        #[allow(non_upper_case_globals)]
        const #path_ident: &[&str] = &[
            #(#command_path),*
        ];

        #[doc(hidden)]
        #[allow(non_upper_case_globals)]
        const #aliases_ident: &[&str] = &[
            #(#aliases),*
        ];

        #[doc(hidden)]
        fn #trampoline_ident(parsed: &::clurp::ParsedCommand) -> ::clurp::Result<::clurp::ExitStatus> {
            #(#extractors)*
            let outcome = #fn_ident(#(#call_args),*)?;
            Ok(::clurp::IntoClurpExitStatus::into_exit_status(outcome))
        }

        ::clurp::inventory::submit! {
            ::clurp::Entrypoint {
                command_path: #path_ident,
                file: #source_file,
                module_path: #source_module_path,
                line: #source_line,
                mode: #command_mode,
                aliases: #aliases_ident,
                help: #help,
                long_help: #long_help,
                hidden: #hidden,
                deprecated: #deprecated,
                args: #args_ident,
                invoke: #trampoline_ident,
            }
        }
    })
}

#[derive(Clone)]
struct CommandModel {
    mode: MacroFlavor,
    command_path: Vec<String>,
    aliases: Vec<String>,
    about: Option<String>,
    long_about: Option<String>,
    hidden: bool,
    deprecated: Option<String>,
    args: Vec<ArgModel>,
}

impl CommandModel {
    fn from_parts(flavor: MacroFlavor, attr: MetaList, item_fn: &ItemFn) -> syn::Result<Self> {
        validate_signature(item_fn)?;

        let options = CommandOptions::parse(attr)?;
        let mut args = Vec::new();

        for input in &item_fn.sig.inputs {
            let FnArg::Typed(pat_type) = input else {
                return Err(Error::new_spanned(input, "clurp commands cannot take self receivers"));
            };

            let Pat::Ident(pat_ident) = pat_type.pat.as_ref() else {
                return Err(Error::new_spanned(
                    &pat_type.pat,
                    "clurp only supports identifier parameters",
                ));
            };

            let arg_options = ArgOptions::parse(&pat_type.attrs)?;
            args.push(ArgModel::from_parts(
                flavor,
                pat_ident.ident.clone(),
                (*pat_type.ty).clone(),
                arg_options,
            )?);
        }

        let command_path = if let Some(path) = options.path {
            path
        } else {
            vec![options.name.unwrap_or_else(|| to_kebab_case(&item_fn.sig.ident.to_string()))]
        };

        Ok(Self {
            mode: flavor,
            command_path,
            aliases: options.aliases,
            about: options.about,
            long_about: options.long_about,
            hidden: options.hidden,
            deprecated: options.deprecated,
            args,
        })
    }
}

#[derive(Clone)]
struct ArgModel {
    ident: Ident,
    rust_name: String,
    cli_name: String,
    ty: Type,
    value_ty: Type,
    kind: ArgKindModel,
    short: Option<char>,
    long: Option<String>,
    required: bool,
    repeated: bool,
    default_value: Option<String>,
    env: Option<String>,
    help: Option<String>,
}

impl ArgModel {
    fn from_parts(flavor: MacroFlavor, ident: Ident, ty: Type, options: ArgOptions) -> syn::Result<Self> {
        if options.short.is_some() && options.positional {
            return Err(Error::new_spanned(&ident, "#[arg(short)] cannot be combined with #[arg(positional)]"));
        }

        if options.long.is_some() && options.positional {
            return Err(Error::new_spanned(&ident, "#[arg(long)] cannot be combined with #[arg(positional)]"));
        }

        let type_shape = TypeShape::classify(&ty)?;
        let rust_name = ident.to_string();
        let cli_name = to_kebab_case(&rust_name);
        let explicit_option = options.short.is_some() || options.long.is_some();

        match flavor {
            MacroFlavor::Strict => {
                if options.short.is_some() || options.long.is_some() {
                    return Err(Error::new_spanned(
                        &ident,
                        "#[clurp] is strict positional mode; #[arg(short)] and #[arg(long)] are not allowed",
                    ));
                }

                if options.default_value.is_some() || options.env.is_some() {
                    return Err(Error::new_spanned(
                        &ident,
                        "#[clurp] is strict positional mode; #[arg(default = ...)] and #[arg(env = ...)] are not allowed",
                    ));
                }

                if matches!(type_shape, TypeShape::Option(_)) {
                    return Err(Error::new_spanned(
                        &ident,
                        "#[clurp] is strict positional mode; Option<T> parameters are not allowed",
                    ));
                }
            }
            MacroFlavor::Flexible => {}
        }

        let kind = match flavor {
            MacroFlavor::Strict => ArgKindModel::Positional,
            MacroFlavor::Flexible => {
                if options.positional {
                    ArgKindModel::Positional
                } else if explicit_option {
                    if matches!(type_shape, TypeShape::Bool) {
                        ArgKindModel::Flag
                    } else {
                        ArgKindModel::Option
                    }
                } else if matches!(type_shape, TypeShape::Bool) {
                    ArgKindModel::Flag
                } else {
                    ArgKindModel::Positional
                }
            }
        };

        if matches!(kind, ArgKindModel::Flag) && !matches!(type_shape, TypeShape::Bool) {
            return Err(Error::new_spanned(
                &ident,
                "only plain bool parameters can be used as flags in the minimal implementation",
            ));
        }

        if matches!(kind, ArgKindModel::Flag) && (options.default_value.is_some() || options.env.is_some()) {
            return Err(Error::new_spanned(
                &ident,
                "flags do not support #[arg(default = ...)] or #[arg(env = ...)] in the minimal implementation",
            ));
        }

        let repeated = matches!(type_shape, TypeShape::Vec(_));
        let value_ty = type_shape.value_ty();
        let required = match flavor {
            MacroFlavor::Strict => matches!(type_shape, TypeShape::Plain(_) | TypeShape::Bool),
            MacroFlavor::Flexible => match type_shape {
                TypeShape::Plain(_) => !matches!(kind, ArgKindModel::Flag) && options.default_value.is_none(),
                TypeShape::Option(_) | TypeShape::Vec(_) | TypeShape::Bool => false,
            },
        };

        let long = match kind {
            ArgKindModel::Flag | ArgKindModel::Option => match options.long {
                Some(Some(name)) => Some(name),
                Some(None) => Some(cli_name.clone()),
                None if matches!(kind, ArgKindModel::Flag) => Some(cli_name.clone()),
                None => None,
            },
            ArgKindModel::Positional => None,
        };

        let short = match kind {
            ArgKindModel::Flag | ArgKindModel::Option => match options.short {
                Some(Some(short)) => Some(short),
                Some(None) => cli_name.chars().find(|ch| ch.is_ascii_alphanumeric()),
                None => None,
            },
            ArgKindModel::Positional => None,
        };

        Ok(Self {
            ident,
            rust_name,
            cli_name,
            ty,
            value_ty,
            kind,
            short,
            long,
            required,
            repeated,
            default_value: options.default_value,
            env: options.env,
            help: options.help,
        })
    }

    fn to_tokens(&self) -> proc_macro2::TokenStream {
        let rust_name = LitStr::new(&self.rust_name, Span::call_site());
        let cli_name = LitStr::new(&self.cli_name, Span::call_site());
        let kind = self.kind.arg_kind_tokens();
        let short = option_lit_char(self.short);
        let long = option_lit_str(self.long.as_deref());
        let default_value = option_lit_str(self.default_value.as_deref());
        let env = option_lit_str(self.env.as_deref());
        let help = option_lit_str(self.help.as_deref());
        let required = self.required;
        let repeated = self.repeated;

        quote! {
            ::clurp::ArgSpec {
                rust_name: #rust_name,
                cli_name: #cli_name,
                kind: #kind,
                short: #short,
                long: #long,
                required: #required,
                repeated: #repeated,
                default_value: #default_value,
                env: #env,
                help: #help,
            }
        }
    }

    fn extractor_tokens(&self) -> proc_macro2::TokenStream {
        let ident = &self.ident;
        let rust_name = LitStr::new(&self.rust_name, Span::call_site());
        let ty = &self.ty;
        let value_ty = &self.value_ty;

        match self.kind {
            ArgKindModel::Flag => quote! {
                let #ident = parsed.flag(#rust_name);
            },
            ArgKindModel::Positional | ArgKindModel::Option => {
                if self.repeated {
                    quote! {
                        let #ident = parsed.many::<#value_ty>(#rust_name)?;
                    }
                } else if is_option_type(ty) {
                    quote! {
                        let #ident = parsed.optional::<#value_ty>(#rust_name)?;
                    }
                } else {
                    quote! {
                        let #ident = parsed.required::<#ty>(#rust_name)?;
                    }
                }
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum MacroFlavor {
    Strict,
    Flexible,
}

impl MacroFlavor {
    fn mode_tokens(self) -> proc_macro2::TokenStream {
        match self {
            Self::Strict => quote!(::clurp::CommandMode::Strict),
            Self::Flexible => quote!(::clurp::CommandMode::Flexible),
        }
    }
}

#[derive(Clone, Copy)]
enum ArgKindModel {
    Positional,
    Option,
    Flag,
}

impl ArgKindModel {
    fn arg_kind_tokens(self) -> proc_macro2::TokenStream {
        match self {
            Self::Positional => quote!(::clurp::ArgKind::Positional),
            Self::Option => quote!(::clurp::ArgKind::Option),
            Self::Flag => quote!(::clurp::ArgKind::Flag),
        }
    }
}

enum TypeShape {
    Plain(Type),
    Option(Type),
    Vec(Type),
    Bool,
}

impl TypeShape {
    fn classify(ty: &Type) -> syn::Result<Self> {
        if is_bool_type(ty) {
            return Ok(Self::Bool);
        }

        if let Some(inner) = unwrap_generic(ty, "Option") {
            return Ok(Self::Option(inner));
        }

        if let Some(inner) = unwrap_generic(ty, "Vec") {
            return Ok(Self::Vec(inner));
        }

        if matches!(ty, Type::Reference(_)) {
            return Err(Error::new_spanned(
                ty,
                "borrowed parameters are not supported in the minimal implementation",
            ));
        }

        Ok(Self::Plain(ty.clone()))
    }

    fn value_ty(&self) -> Type {
        match self {
            Self::Plain(ty) | Self::Option(ty) | Self::Vec(ty) => ty.clone(),
            Self::Bool => syn::parse_quote!(bool),
        }
    }
}

#[derive(Default)]
struct CommandOptions {
    name: Option<String>,
    path: Option<Vec<String>>,
    aliases: Vec<String>,
    about: Option<String>,
    long_about: Option<String>,
    hidden: bool,
    deprecated: Option<String>,
}

impl CommandOptions {
    fn parse(attr: MetaList) -> syn::Result<Self> {
        let mut options = Self::default();

        for meta in attr.items {
            match meta {
                Meta::Path(path) if path.is_ident("hidden") => options.hidden = true,
                Meta::NameValue(name_value) if name_value.path.is_ident("name") => {
                    options.name = Some(expect_string(&name_value.value, "name")?);
                }
                Meta::NameValue(name_value) if name_value.path.is_ident("alias") => {
                    options.aliases.push(expect_string(&name_value.value, "alias")?);
                }
                Meta::NameValue(name_value) if name_value.path.is_ident("about") => {
                    options.about = Some(expect_string(&name_value.value, "about")?);
                }
                Meta::NameValue(name_value) if name_value.path.is_ident("long_about") => {
                    options.long_about = Some(expect_string(&name_value.value, "long_about")?);
                }
                Meta::NameValue(name_value) if name_value.path.is_ident("deprecated") => {
                    options.deprecated = Some(expect_string(&name_value.value, "deprecated")?);
                }
                Meta::NameValue(name_value) if name_value.path.is_ident("path") => {
                    let path = expect_string(&name_value.value, "path")?;
                    let segments = path.split_whitespace().map(str::to_string).collect::<Vec<_>>();
                    if segments.is_empty() {
                        return Err(Error::new_spanned(name_value, "path cannot be empty"));
                    }
                    options.path = Some(segments);
                }
                other => {
                    return Err(Error::new_spanned(
                        other,
                        "unsupported command option in the minimal implementation",
                    ));
                }
            }
        }

        Ok(options)
    }
}

#[derive(Default)]
struct ArgOptions {
    short: Option<Option<char>>,
    long: Option<Option<String>>,
    positional: bool,
    default_value: Option<String>,
    env: Option<String>,
    help: Option<String>,
}

impl ArgOptions {
    fn parse(attrs: &[Attribute]) -> syn::Result<Self> {
        let mut options = Self::default();

        for attr in attrs {
            if !attr.path().is_ident("arg") {
                continue;
            }

            let metas = attr.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)?;
            for meta in metas {
                match meta {
                    Meta::Path(path) if path.is_ident("short") => options.short = Some(None),
                    Meta::Path(path) if path.is_ident("long") => options.long = Some(None),
                    Meta::Path(path) if path.is_ident("positional") => options.positional = true,
                    Meta::NameValue(name_value) if name_value.path.is_ident("short") => {
                        options.short = Some(Some(expect_char(&name_value.value, "short")?));
                    }
                    Meta::NameValue(name_value) if name_value.path.is_ident("long") => {
                        options.long = Some(Some(expect_string(&name_value.value, "long")?));
                    }
                    Meta::NameValue(name_value) if name_value.path.is_ident("default") => {
                        options.default_value = Some(expect_string(&name_value.value, "default")?);
                    }
                    Meta::NameValue(name_value) if name_value.path.is_ident("env") => {
                        options.env = Some(expect_string(&name_value.value, "env")?);
                    }
                    Meta::NameValue(name_value) if name_value.path.is_ident("help") => {
                        options.help = Some(expect_string(&name_value.value, "help")?);
                    }
                    other => {
                        return Err(Error::new_spanned(
                            other,
                            "unsupported #[arg(...)] option in the minimal implementation",
                        ));
                    }
                }
            }
        }

        Ok(options)
    }
}

fn validate_signature(item_fn: &ItemFn) -> syn::Result<()> {
    if item_fn.sig.asyncness.is_some() {
        return Err(Error::new_spanned(&item_fn.sig.asyncness, "async commands are not supported yet"));
    }

    if item_fn.sig.constness.is_some() {
        return Err(Error::new_spanned(&item_fn.sig.constness, "const commands are not supported"));
    }

    if item_fn.sig.unsafety.is_some() {
        return Err(Error::new_spanned(&item_fn.sig.unsafety, "unsafe commands are not supported"));
    }

    if !item_fn.sig.generics.params.is_empty() {
        return Err(Error::new_spanned(&item_fn.sig.generics, "generic commands are not supported"));
    }

    match &item_fn.sig.output {
        ReturnType::Type(_, ty) if is_result_type(ty) => Ok(()),
        ReturnType::Type(_, ty) => Err(Error::new_spanned(
            ty,
            "clurp commands must return Result<T> where T is () or ExitStatus",
        )),
        ReturnType::Default => Err(Error::new_spanned(
            &item_fn.sig.ident,
            "clurp commands must return Result<T> where T is () or ExitStatus",
        )),
    }
}

fn strip_arg_attributes(item_fn: &mut ItemFn) {
    for input in &mut item_fn.sig.inputs {
        if let FnArg::Typed(pat_type) = input {
            pat_type.attrs.retain(|attr| !attr.path().is_ident("arg"));
        }
    }
}

fn to_kebab_case(name: &str) -> String {
    let mut output = String::new();

    for (index, ch) in name.chars().enumerate() {
        if ch == '_' {
            output.push('-');
            continue;
        }

        if ch.is_ascii_uppercase() {
            if index > 0 {
                output.push('-');
            }
            output.push(ch.to_ascii_lowercase());
            continue;
        }

        output.push(ch);
    }

    output
}

fn unwrap_generic(ty: &Type, name: &str) -> Option<Type> {
    let Type::Path(TypePath { path, .. }) = ty else {
        return None;
    };
    let segment = path.segments.last()?;
    if segment.ident != name {
        return None;
    }

    let syn::PathArguments::AngleBracketed(arguments) = &segment.arguments else {
        return None;
    };
    let syn::GenericArgument::Type(inner) = arguments.args.first()? else {
        return None;
    };
    Some(inner.clone())
}

fn is_bool_type(ty: &Type) -> bool {
    matches!(ty, Type::Path(type_path) if type_path.path.is_ident("bool"))
}

fn is_option_type(ty: &Type) -> bool {
    unwrap_generic(ty, "Option").is_some()
}

fn is_result_type(ty: &Type) -> bool {
    let Type::Path(TypePath { path, .. }) = ty else {
        return false;
    };
    path.segments.last().map(|segment| segment.ident == "Result").unwrap_or(false)
}

fn expect_string(expr: &syn::Expr, name: &str) -> syn::Result<String> {
    match expr {
        syn::Expr::Lit(expr_lit) => match &expr_lit.lit {
            Lit::Str(value) => Ok(value.value()),
            other => Err(Error::new_spanned(other, format!("{name} expects a string literal"))),
        },
        other => Err(Error::new_spanned(other, format!("{name} expects a string literal"))),
    }
}

fn expect_char(expr: &syn::Expr, name: &str) -> syn::Result<char> {
    match expr {
        syn::Expr::Lit(expr_lit) => match &expr_lit.lit {
            Lit::Char(value) => Ok(value.value()),
            Lit::Str(value) => {
                let value = value.value();
                let mut chars = value.chars();
                match (chars.next(), chars.next()) {
                    (Some(ch), None) => Ok(ch),
                    _ => Err(Error::new_spanned(value.clone(), format!("{name} expects a single character"))),
                }
            }
            other => Err(Error::new_spanned(other, format!("{name} expects a character literal"))),
        },
        other => Err(Error::new_spanned(other, format!("{name} expects a character literal"))),
    }
}

fn option_lit_str(value: Option<&str>) -> proc_macro2::TokenStream {
    match value {
        Some(value) => {
            let value = LitStr::new(value, Span::call_site());
            quote!(Some(#value))
        }
        None => quote!(None),
    }
}

fn option_lit_char(value: Option<char>) -> proc_macro2::TokenStream {
    match value {
        Some(value) => {
            let value = LitChar::new(value, Span::call_site());
            quote!(Some(#value))
        }
        None => quote!(None),
    }
}

struct MetaList {
    items: Punctuated<Meta, Token![,]>,
}

impl Parse for MetaList {
    fn parse(input: ParseStream<'_>) -> syn::Result<Self> {
        Ok(Self {
            items: Punctuated::parse_terminated(input)?,
        })
    }
}
