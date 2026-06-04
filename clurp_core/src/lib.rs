use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use std::{
    any::Any,
    collections::{HashMap, VecDeque},
    fmt::Display,
};
use syn::{Error as synError, GenericArgument, PathArguments, Type, TypePath};

use snakebab::Snakebab;

inventory::collect!(ClurpCommand);

mod inner_macro;
mod snakebab;

pub use inner_macro::clurp_inner;

/// bool -> Bool flag
/// Option<bool> -> OptionBool
/// T -> Positional
/// Option<T> -> Named
/// Vec<T> -> Variadic
fn get_parameter_kind(ty: &Type) -> syn::Result<(ClurpParameterKind, &TypePath)> {
    let (outer, inner) = parse_parameter_type(ty)?;

    if outer.is_none() {
        // it's not an Option or Vec

        if is_type_path_with_ident(inner, "bool") {
            return Ok((ClurpParameterKind::Bool, inner));
        }

        // so it must be a regular positional parameter
        return Ok((ClurpParameterKind::Positional, inner));
    }

    let outer = outer.unwrap();

    if is_type_path_with_ident(outer, "Option") {
        if is_type_path_with_ident(inner, "bool") {
            return Ok((ClurpParameterKind::OptionBool, inner));
        } else {
            return Ok((ClurpParameterKind::Named, inner));
        }
    } else if is_type_path_with_ident(outer, "Vec") {
        return Ok((ClurpParameterKind::Variadic, inner));
    }

    return Err(synError::new_spanned(ty, "Unsupported parameter type"));
}

// checks if a type is a simple path type with the given identifier, e.g. `i32`, `String`, etc
// understand this is the more practical/idiomatic way that proc macros check for types given limitations of operating at AST level
// but todo to check this
fn is_type_path_with_ident(type_path: &TypePath, ident_str: &str) -> bool {
    if let Some(last_segment) = type_path.path.segments.last() {
        return last_segment.ident == ident_str;
    }
    return false;
}

/// T -> Ok(None, T)
/// Option<T> -> Ok(Some(Option), T)
/// Vec<T> -> Ok(Some(Vec), T)
fn parse_parameter_type(ty: &Type) -> syn::Result<(Option<&TypePath>, &TypePath)> {
    let type_path = if let syn::Type::Path(type_path) = ty {
        type_path
    } else {
        return Err(synError::new_spanned(
            ty,
            "Only simple path types (i32, String, etc) are supported",
        ));
    };

    if is_type_path_with_ident(type_path, "Option") || is_type_path_with_ident(type_path, "Vec") {
        let generic_arg_type_path = get_generic_arg_type(type_path)?;
        return Ok((Some(type_path), generic_arg_type_path));
    }

    return Ok((None, type_path));

    fn get_generic_arg_type(type_path: &TypePath) -> syn::Result<&TypePath> {
        let last_segment = type_path.path.segments.last().unwrap();
        let PathArguments::AngleBracketed(angle_args) = &last_segment.arguments else {
            return Err(synError::new_spanned(
                type_path,
                "Expected single generic arg",
            ));
        };
        if angle_args.args.len() != 1 {
            return Err(synError::new_spanned(
                angle_args,
                "Expected single generic arg",
            ));
        }
        let angle_arg = angle_args.args.first().unwrap();
        let generic_arg_type = if let GenericArgument::Type(ty) = angle_arg {
            ty
        } else {
            return Err(synError::new_spanned(
                angle_arg,
                "Expected type generic arg",
            ));
        };
        let generic_arg_type_path = if let syn::Type::Path(type_path) = generic_arg_type {
            type_path
        } else {
            return Err(synError::new_spanned(
                generic_arg_type,
                "Only simple path types (i32, String, etc) are supported as generic args",
            ));
        };
        Ok(generic_arg_type_path)
    }
}

pub struct ClurpCommand {
    pub name: &'static str,
    pub parameters: &'static [ClurpFunctionParameter],
    pub handler: fn(argv: &[String]) -> ClurpResult,
    pub module_path: &'static str,
    pub file: &'static str,
    pub line: u32,
}

pub type ClurpResult = std::result::Result<Value, Error>;

pub trait Print {
    fn print_ok_err_help(&self);
    fn print_err(&self);
    fn print_ok(&self);
    fn print_result(&self) {
        self.print_ok();
        self.print_err();
    }
}

impl Print for ClurpResult {
    fn print_err(&self) {
        if let Err(err) = self {
            eprintln!("Error: {:?}", err);
        }
    }

    fn print_ok(&self) {
        if let Ok(val) = self {
            println!("Output: {:?}", val);
        }
    }

    fn print_ok_err_help(&self) {
        match self {
            Ok(val) => println!("Output: {:?}", val),
            Err(Error::DispatchError(ClurpDispatchError::NoCommandProvided)) => print_help(),
            Err(Error::DispatchError(ClurpDispatchError::NoCommandFound)) => print_help(),
            Err(err) => eprintln!("Error: {:?}", err),
        }
    }
}

pub enum Value {
    Unit,
    Bool(bool),
    I8(i8),
    I16(i16),
    I32(i32),
    I64(i64),
    U8(u8),
    U16(u16),
    U32(u32),
    U64(u64),
    F32(f32),
    F64(f64),
    Char(char),
    String(String),
    BoxDisplay(BoxDisplay),
    BoxAny(BoxAny),
}

impl std::fmt::Debug for Value {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Value::Unit => write!(f, "()"),
            Value::Bool(bool) => write!(f, "{}", bool),
            Value::I8(i8) => write!(f, "{}", i8),
            Value::I16(i16) => write!(f, "{}", i16),
            Value::I32(i32) => write!(f, "{}", i32),
            Value::I64(i64) => write!(f, "{}", i64),
            Value::U8(u8) => write!(f, "{}", u8),
            Value::U16(u16) => write!(f, "{}", u16),
            Value::U32(u32) => write!(f, "{}", u32),
            Value::U64(u64) => write!(f, "{}", u64),
            Value::F32(f32) => write!(f, "{}", f32),
            Value::F64(f64) => write!(f, "{}", f64),
            Value::Char(char) => write!(f, "{}", char),
            Value::String(str) => write!(f, "{}", str),
            Value::BoxDisplay(d) => write!(f, "{}", d),
            Value::BoxAny(_) => write!(f, "<any>"),
        }
    }
}

pub trait IntoClurpValue {
    fn into_clurp_value(self) -> Value;
}

impl IntoClurpValue for Value {
    fn into_clurp_value(self) -> Value {
        self
    }
}

impl IntoClurpValue for () {
    fn into_clurp_value(self) -> Value {
        Value::Unit
    }
}

impl IntoClurpValue for i32 {
    fn into_clurp_value(self) -> Value {
        Value::I32(self)
    }
}

impl IntoClurpValue for f64 {
    fn into_clurp_value(self) -> Value {
        Value::F64(self)
    }
}

impl IntoClurpValue for BoxDisplay {
    fn into_clurp_value(self) -> Value {
        Value::BoxDisplay(self)
    }
}

impl IntoClurpValue for BoxAny {
    fn into_clurp_value(self) -> Value {
        Value::BoxAny(self)
    }
}

impl IntoClurpValue for String {
    fn into_clurp_value(self) -> Value {
        Value::String(self)
    }
}

impl<T> IntoClurpResult for T
where
    T: IntoClurpValue,
{
    fn into_clurp_result(self) -> ClurpResult {
        Ok(self.into_clurp_value())
    }
}

impl<T, U> IntoClurpResult for std::result::Result<T, U>
where
    T: IntoClurpValue,
    U: IntoClurpError,
{
    fn into_clurp_result(self) -> ClurpResult {
        match self {
            Ok(val) => Ok(val.into_clurp_value()),
            Err(err) => Err(err.into_clurp_error()),
        }
    }
}

pub trait IntoClurpResult {
    fn into_clurp_result(self) -> ClurpResult;
}

pub trait IntoClurpError {
    fn into_clurp_error(self) -> Error;
}

impl<T> IntoClurpError for T
where
    T: std::error::Error + Send + Sync + 'static,
{
    fn into_clurp_error(self) -> Error {
        Error::BoxedError(BoxedError(Box::new(self)))
    }
}

impl IntoClurpError for Value {
    fn into_clurp_error(self) -> Error {
        Error::Value(self)
    }
}

impl IntoClurpError for BoxedError {
    fn into_clurp_error(self) -> Error {
        Error::BoxedError(self)
    }
}
#[derive(Debug)]
pub enum Error {
    DispatchError(ClurpDispatchError),
    BoxedError(BoxedError),
    Value(Value),
}

#[derive(Debug)]
#[allow(unused)]
pub struct BoxedError(Box<dyn std::error::Error + Send + Sync + 'static>);
pub struct BoxDisplay(Box<dyn Display + Send + Sync + 'static>);

#[allow(unused)]
pub struct BoxAny(Box<dyn Any + Send + Sync + 'static>);

impl Display for BoxDisplay {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

#[derive(Debug)]
pub enum ClurpDispatchError {
    NoCommandProvided,
    NoCommandFound,
    ArgumentParseError,
    UnknownOption(String),
    UnknownPositional(String),
    MissingPositional { parameter_name: String },
}

impl Display for ClurpDispatchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ClurpDispatchError::NoCommandProvided => write!(f, "No command provided"),
            ClurpDispatchError::NoCommandFound => write!(f, "No command found"),
            ClurpDispatchError::ArgumentParseError => write!(f, "Failed to parse arguments"),
            ClurpDispatchError::UnknownOption(opt) => write!(f, "Unknown option '{}'", opt),
            ClurpDispatchError::UnknownPositional(arg) => {
                write!(f, "Unknown positional argument '{}'", arg)
            }
            ClurpDispatchError::MissingPositional { parameter_name } => {
                write!(
                    f,
                    "Missing required positional argument '{}'",
                    parameter_name
                )
            }
        }
    }
}
pub struct ClurpFunctionParameter {
    pub idx: usize,
    pub name: &'static str,
    pub ty: &'static str,
    pub kind: ClurpParameterKind,
}

#[derive(PartialEq, Eq, Debug)]
pub enum ClurpParameterKind {
    Bool,
    OptionBool,
    Positional,
    Named,
    Variadic,
}

fn to_token(kind: &ClurpParameterKind) -> TokenStream2 {
    match kind {
        ClurpParameterKind::Bool => quote! { ::clurp::ClurpParameterKind::Bool },
        ClurpParameterKind::OptionBool => quote! { ::clurp::ClurpParameterKind::OptionBool },
        ClurpParameterKind::Positional => quote! { ::clurp::ClurpParameterKind::Positional },
        ClurpParameterKind::Named => quote! { ::clurp::ClurpParameterKind::Named },
        ClurpParameterKind::Variadic => quote! { ::clurp::ClurpParameterKind::Variadic },
    }
}

pub enum ParameterBinding<'a, 'b> {
    Flag(&'b ClurpFunctionParameter, bool),
    Parseable(&'b ClurpFunctionParameter, &'a str),
    ErrorUnknownPositional(&'a str), // positional argument
    ErrorUnknownOption(&'a str),     // unknown named argument
}

pub fn argv_to_params<'a, 'b>(
    argv: &'a [String],
    parameters: &'b [ClurpFunctionParameter],
) -> Vec<ParameterBinding<'a, 'b>> {
    let mut ret = vec![];
    let mut argv = argv.iter().enumerate();
    let mut passed_sentinel = false;

    let mut parameters_lookup: HashMap<Snakebab<'_>, &ClurpFunctionParameter> = HashMap::new();
    let mut positional_parameters = VecDeque::new();
    // capture the first variadic parameter if it exists, we will use it to capture any extra positionals after we've exhausted all regular positionals
    for parameter in parameters {
        parameters_lookup.insert(parameter.name.into(), parameter);
        if parameter.kind == ClurpParameterKind::Positional {
            positional_parameters.push_back(parameter);
        }
    }
    let last_variadic_parameter = match parameters.last() {
        Some(param) if param.kind == ClurpParameterKind::Variadic => Some(param),
        _ => None,
    };

    while let Some((_idx, arg)) = argv.next() {
        if arg == "--" {
            passed_sentinel = true;
            continue;
        }

        let named = !passed_sentinel && arg.starts_with("--");

        if named {
            let name = &arg[2..];
            let parameter = parameters_lookup.get(&name.into());

            // first search for arg name
            if let Some(parameter) = parameter {
                if parameter.kind == ClurpParameterKind::Bool
                    || parameter.kind == ClurpParameterKind::OptionBool
                {
                    // it's a flag
                    ret.push(ParameterBinding::Flag(parameter, true));
                    continue;
                } else {
                    // it's some named value, need to get next argv for the actual value
                    if let Some((_next_idx, next_argv)) = argv.next() {
                        // could be named single or named variadic here
                        ret.push(ParameterBinding::Parseable(parameter, next_argv));
                        continue;
                    } else {
                        // todo error missing value for named argument
                        ret.push(ParameterBinding::ErrorUnknownOption(arg));
                    }
                }
            }

            // search for inverted flag - note we don't search for named value here, only inverted
            if arg.starts_with("--no-") {
                let name = &arg[5..];
                let parameter = parameters_lookup.get(&name.into());

                if let Some(parameter) = parameter {
                    if parameter.kind == ClurpParameterKind::Bool
                        || parameter.kind == ClurpParameterKind::OptionBool
                    {
                        // it's a negated flag
                        ret.push(ParameterBinding::Flag(parameter, false));
                        continue;
                    } else {
                        // todo error named argument cannot be used as a negated flag
                        ret.push(ParameterBinding::ErrorUnknownOption(arg));
                        continue;
                    }
                }
                // todo error unnamed flag
            }

            ret.push(ParameterBinding::ErrorUnknownOption(arg));
        } else {
            // it's a positional argument
            if let Some(parameter) = positional_parameters.pop_front() {
                // it's a regular positional parameter
                ret.push(ParameterBinding::Parseable(parameter, arg));
            } else if let Some(parameter) = last_variadic_parameter {
                // it's a positional named variadic parameter
                ret.push(ParameterBinding::Parseable(parameter, arg));
            } else {
                // todo error too many positionals
                ret.push(ParameterBinding::ErrorUnknownPositional(arg));
            }
        }
    }
    ret
}

pub fn dispatch() -> ClurpResult {
    let args: Vec<_> = std::env::args().skip(1).collect();

    let Some(subcmd) = args.get(0) else {
        return Err(Error::DispatchError(ClurpDispatchError::NoCommandProvided));
    };

    let cmds = inventory::iter::<ClurpCommand>
        .into_iter()
        .collect::<Vec<_>>();

    for cmd in cmds {
        if cmd.name == subcmd {
            return (cmd.handler)(&args[1..]);
        }
    }
    Err(Error::DispatchError(ClurpDispatchError::NoCommandFound))
}

pub fn get_cmds() -> Vec<&'static ClurpCommand> {
    inventory::iter::<ClurpCommand>
        .into_iter()
        .collect::<Vec<_>>()
}

pub fn print_help() {
    let mut cmds = inventory::iter::<ClurpCommand>
        .into_iter()
        .collect::<Vec<_>>();

    cmds.sort_by(|a, b| a.name.cmp(b.name));

    if cmds.len() == 0 {
        println!("No commands found");
        return;
    }

    println!("Available commands:");
    for cmd in cmds {
        println!(
            "  {} (in {} {}:{})",
            cmd.name, cmd.module_path, cmd.file, cmd.line
        );
        for param in cmd.parameters {
            match param.kind {
                ClurpParameterKind::Bool | ClurpParameterKind::OptionBool => {
                    println!("    --{} / --no-{} (boolean flag)", param.name, param.name);
                }
                ClurpParameterKind::Positional => {
                    println!("    {} (positional : {})", param.name, param.ty);
                }
                ClurpParameterKind::Named => {
                    println!("    --{} <value> (named : {})", param.name, param.ty);
                }
                ClurpParameterKind::Variadic => {
                    println!("    {}... (variadic positional : {})", param.name, param.ty);
                }
            }
        }
    }
}
