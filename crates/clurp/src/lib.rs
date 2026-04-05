pub use clurp_macros::{clurp, clurpflex};
pub use inventory;

use std::collections::{BTreeMap, HashMap};
use std::ffi::OsString;
use std::fmt;
use std::str::FromStr;
use std::sync::OnceLock;

pub type Result<T> = std::result::Result<T, ClurpError>;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ExitStatus {
    Success,
    Code(i32),
}

impl ExitStatus {
    pub const fn success() -> Self {
        Self::Success
    }

    pub const fn code(code: i32) -> Self {
        Self::Code(code)
    }

    pub const fn exit_code(self) -> i32 {
        match self {
            Self::Success => 0,
            Self::Code(code) => code,
        }
    }
}

pub trait IntoClurpExitStatus {
    fn into_exit_status(self) -> ExitStatus;
}

impl IntoClurpExitStatus for () {
    fn into_exit_status(self) -> ExitStatus {
        ExitStatus::Success
    }
}

impl IntoClurpExitStatus for ExitStatus {
    fn into_exit_status(self) -> ExitStatus {
        self
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ArgKind {
    Positional,
    Option,
    Flag,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CommandMode {
    Strict,
    Flexible,
}

#[derive(Clone, Copy, Debug)]
pub struct ArgSpec {
    pub rust_name: &'static str,
    pub cli_name: &'static str,
    pub kind: ArgKind,
    pub short: Option<char>,
    pub long: Option<&'static str>,
    pub required: bool,
    pub repeated: bool,
    pub default_value: Option<&'static str>,
    pub env: Option<&'static str>,
    pub help: Option<&'static str>,
}

impl ArgSpec {
    fn display_name(&self) -> String {
        match self.kind {
            ArgKind::Positional => self.cli_name.to_string(),
            ArgKind::Option | ArgKind::Flag => {
                if let Some(long) = self.long {
                    format!("--{long}")
                } else if let Some(short) = self.short {
                    format!("-{short}")
                } else {
                    self.cli_name.to_string()
                }
            }
        }
    }
}

#[derive(Debug)]
pub struct Entrypoint {
    pub command_path: &'static [&'static str],
    pub file: &'static str,
    pub module_path: &'static str,
    pub line: u32,
    pub mode: CommandMode,
    pub aliases: &'static [&'static str],
    pub help: Option<&'static str>,
    pub long_help: Option<&'static str>,
    pub hidden: bool,
    pub deprecated: Option<&'static str>,
    pub args: &'static [ArgSpec],
    pub invoke: fn(&ParsedCommand) -> Result<ExitStatus>,
}

impl Entrypoint {
    pub fn command_name(&self) -> String {
        join_segments(self.command_path)
    }

    pub fn source_label(&self) -> String {
        format!("{}:{} ({})", self.file, self.line, self.module_path)
    }
}

inventory::collect!(Entrypoint);

#[derive(Clone, Debug)]
pub enum ClurpError {
    Registry(String),
    Parse(String),
    UnknownCommand(String),
    UnknownOption(String),
    MissingValue(String),
    MissingArgument(String),
    Conversion {
        arg: String,
        value: String,
        message: String,
    },
}

impl fmt::Display for ClurpError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Registry(message) => write!(f, "registry error: {message}"),
            Self::Parse(message) => write!(f, "parse error: {message}"),
            Self::UnknownCommand(message) => write!(f, "unknown command: {message}"),
            Self::UnknownOption(message) => write!(f, "unknown option: {message}"),
            Self::MissingValue(message) => write!(f, "missing value for {message}"),
            Self::MissingArgument(message) => write!(f, "missing required argument {message}"),
            Self::Conversion { arg, value, message } => {
                write!(f, "failed to parse {arg} from '{value}': {message}")
            }
        }
    }
}

impl std::error::Error for ClurpError {}

pub trait ParseValue: Sized {
    fn parse_value(raw: &str, arg_name: &str) -> Result<Self>;
}

impl<T> ParseValue for T
where
    T: FromStr,
    T::Err: fmt::Display,
{
    fn parse_value(raw: &str, arg_name: &str) -> Result<Self> {
        T::from_str(raw).map_err(|err| ClurpError::Conversion {
            arg: arg_name.to_string(),
            value: raw.to_string(),
            message: err.to_string(),
        })
    }
}

#[derive(Debug)]
pub struct ParsedCommand {
    entrypoint: &'static Entrypoint,
    values: HashMap<&'static str, Vec<String>>,
    flags: HashMap<&'static str, bool>,
}

impl ParsedCommand {
    fn new(entrypoint: &'static Entrypoint) -> Self {
        Self {
            entrypoint,
            values: HashMap::new(),
            flags: HashMap::new(),
        }
    }

    pub fn entrypoint(&self) -> &'static Entrypoint {
        self.entrypoint
    }

    pub fn required<T>(&self, rust_name: &str) -> Result<T>
    where
        T: ParseValue,
    {
        let raw = self
            .values
            .get(rust_name)
            .and_then(|values| values.first())
            .ok_or_else(|| ClurpError::MissingArgument(rust_name.to_string()))?;
        T::parse_value(raw, rust_name)
    }

    pub fn optional<T>(&self, rust_name: &str) -> Result<Option<T>>
    where
        T: ParseValue,
    {
        match self.values.get(rust_name).and_then(|values| values.first()) {
            Some(raw) => T::parse_value(raw, rust_name).map(Some),
            None => Ok(None),
        }
    }

    pub fn many<T>(&self, rust_name: &str) -> Result<Vec<T>>
    where
        T: ParseValue,
    {
        self.values
            .get(rust_name)
            .map(|values| {
                values
                    .iter()
                    .map(|raw| T::parse_value(raw, rust_name))
                    .collect()
            })
            .unwrap_or_else(|| Ok(Vec::new()))
    }

    pub fn flag(&self, rust_name: &str) -> bool {
        self.flags.get(rust_name).copied().unwrap_or(false)
    }

    fn push_value(&mut self, rust_name: &'static str, value: String) {
        self.values.entry(rust_name).or_default().push(value);
    }

    fn set_flag(&mut self, rust_name: &'static str) {
        self.flags.insert(rust_name, true);
    }
}

#[derive(Debug)]
pub struct Registry {
    entries: Vec<&'static Entrypoint>,
}

impl Registry {
    fn build() -> Result<Self> {
        let mut entries: Vec<&'static Entrypoint> = inventory::iter::<Entrypoint>.into_iter().collect();

        entries.sort_by(|left, right| left.command_path.cmp(right.command_path));

        let mut seen_paths: BTreeMap<Vec<&'static str>, &'static Entrypoint> = BTreeMap::new();

        for entry in &entries {
            if entry.command_path.is_empty() {
                return Err(ClurpError::Registry(format!(
                    "command path cannot be empty for entry declared at {}",
                    entry.source_label()
                )));
            }

            validate_args(entry)?;

            let canonical = join_segments(entry.command_path);
            if let Some(previous) = seen_paths.insert(entry.command_path.to_vec(), entry) {
                return Err(ClurpError::Registry(format!(
                    "duplicate command path '{}' declared at {} and {}",
                    canonical,
                    previous.source_label(),
                    entry.source_label()
                )));
            }

            for alias in entry.aliases {
                let alias_path = [entry.command_path[..entry.command_path.len() - 1].to_vec(), vec![alias]].concat();
                let rendered = join_segments(&alias_path);
                if let Some(previous) = seen_paths.insert(alias_path, entry) {
                    return Err(ClurpError::Registry(format!(
                        "duplicate command alias '{}' declared at {} and {}",
                        rendered,
                        previous.source_label(),
                        entry.source_label()
                    )));
                }
            }
        }

        Ok(Self { entries })
    }

    pub fn entries(&self) -> &[&'static Entrypoint] {
        &self.entries
    }

    fn resolve(&self, args: &[String]) -> Result<(&'static Entrypoint, usize)> {
        let mut best_match: Option<(&'static Entrypoint, usize)> = None;

        for entry in &self.entries {
            if matches_path(entry.command_path, args) {
                let len = entry.command_path.len();
                if best_match.map(|(_, best_len)| len > best_len).unwrap_or(true) {
                    best_match = Some((entry, len));
                }
            }

            for alias in entry.aliases {
                let alias_path = [entry.command_path[..entry.command_path.len() - 1].to_vec(), vec![*alias]].concat();
                if matches_path(&alias_path, args) {
                    let len = alias_path.len();
                    if best_match.map(|(_, best_len)| len > best_len).unwrap_or(true) {
                        best_match = Some((entry, len));
                    }
                }
            }
        }

        best_match.ok_or_else(|| {
            let attempted = if args.is_empty() {
                "<none>".to_string()
            } else {
                args.join(" ")
            };
            ClurpError::UnknownCommand(attempted)
        })
    }
}

static REGISTRY: OnceLock<Result<Registry>> = OnceLock::new();

pub fn registry() -> Result<&'static Registry> {
    match REGISTRY.get_or_init(Registry::build) {
        Ok(registry) => Ok(registry),
        Err(err) => Err(err.clone()),
    }
}

pub fn dispatch_env() -> Result<ExitStatus> {
    dispatch(std::env::args_os())
}

pub fn dispatch<I>(args: I) -> Result<ExitStatus>
where
    I: IntoIterator<Item = OsString>,
{
    let mut args = args
        .into_iter()
        .map(|value| value.to_string_lossy().into_owned())
        .collect::<Vec<_>>();

    if !args.is_empty() {
        args.remove(0);
    }

    let registry = registry()?;
    let (entrypoint, command_len) = registry.resolve(&args)?;
    let parsed = parse_invocation(entrypoint, &args[command_len..])?;
    (entrypoint.invoke)(&parsed)
}

fn parse_invocation(entrypoint: &'static Entrypoint, args: &[String]) -> Result<ParsedCommand> {
    let mut parsed = ParsedCommand::new(entrypoint);
    let positional_specs = entrypoint
        .args
        .iter()
        .filter(|spec| spec.kind == ArgKind::Positional)
        .collect::<Vec<_>>();

    let long_map = entrypoint
        .args
        .iter()
        .filter_map(|spec| spec.long.map(|long| (long, spec)))
        .collect::<BTreeMap<_, _>>();
    let short_map = entrypoint
        .args
        .iter()
        .filter_map(|spec| spec.short.map(|short| (short, spec)))
        .collect::<BTreeMap<_, _>>();

    let mut position = 0usize;
    let mut positional_index = 0usize;
    let mut only_positionals = false;

    while position < args.len() {
        let token = &args[position];

        if !only_positionals && token == "--" {
            only_positionals = true;
            position += 1;
            continue;
        }

        if !only_positionals && token.starts_with("--") && token.len() > 2 {
            let option = &token[2..];
            let (name, attached_value) = option
                .split_once('=')
                .map(|(left, right)| (left, Some(right.to_string())))
                .unwrap_or((option, None));

            let spec = long_map
                .get(name)
                .copied()
                .ok_or_else(|| ClurpError::UnknownOption(format!("--{name}")))?;

            match spec.kind {
                ArgKind::Flag => {
                    if attached_value.is_some() {
                        return Err(ClurpError::Parse(format!(
                            "flag {} does not take a value",
                            spec.display_name()
                        )));
                    }
                    parsed.set_flag(spec.rust_name);
                    position += 1;
                }
                ArgKind::Option => {
                    let value = match attached_value {
                        Some(value) => value,
                        None => {
                            position += 1;
                            args.get(position)
                                .cloned()
                                .ok_or_else(|| ClurpError::MissingValue(spec.display_name()))?
                        }
                    };
                    parsed.push_value(spec.rust_name, value);
                    position += 1;
                }
                ArgKind::Positional => {
                    return Err(ClurpError::Parse(format!(
                        "{} cannot be used as an option",
                        spec.display_name()
                    )));
                }
            }
            continue;
        }

        if !only_positionals && token.starts_with('-') && token.len() > 1 {
            let mut chars = token[1..].chars().peekable();

            while let Some(short) = chars.next() {
                let spec = short_map
                    .get(&short)
                    .copied()
                    .ok_or_else(|| ClurpError::UnknownOption(format!("-{short}")))?;

                match spec.kind {
                    ArgKind::Flag => parsed.set_flag(spec.rust_name),
                    ArgKind::Option => {
                        let remainder = chars.collect::<String>();
                        let value = if remainder.is_empty() {
                            position += 1;
                            args.get(position)
                                .cloned()
                                .ok_or_else(|| ClurpError::MissingValue(spec.display_name()))?
                        } else {
                            remainder
                        };
                        parsed.push_value(spec.rust_name, value);
                        break;
                    }
                    ArgKind::Positional => {
                        return Err(ClurpError::Parse(format!(
                            "{} cannot be used as a short option",
                            spec.display_name()
                        )));
                    }
                }
            }

            position += 1;
            continue;
        }

        let spec = positional_specs.get(positional_index).copied().ok_or_else(|| {
            ClurpError::Parse(format!("unexpected positional argument '{token}'"))
        })?;

        parsed.push_value(spec.rust_name, token.clone());
        if !spec.repeated {
            positional_index += 1;
        }
        position += 1;
    }

    for spec in entrypoint.args {
        if spec.kind == ArgKind::Flag {
            continue;
        }

        let has_value = parsed.values.get(spec.rust_name).map(|values| !values.is_empty()).unwrap_or(false);
        if has_value {
            continue;
        }

        if let Some(env) = spec.env {
            if let Ok(value) = std::env::var(env) {
                parsed.push_value(spec.rust_name, value);
                continue;
            }
        }

        if let Some(default_value) = spec.default_value {
            parsed.push_value(spec.rust_name, default_value.to_string());
            continue;
        }

        if spec.required {
            return Err(ClurpError::MissingArgument(spec.display_name()));
        }
    }

    Ok(parsed)
}

fn validate_args(entrypoint: &Entrypoint) -> Result<()> {
    let mut seen_rust_names = BTreeMap::new();
    let mut seen_longs = BTreeMap::new();
    let mut seen_shorts = BTreeMap::new();
    let command_name = entrypoint.command_name();
    let source_label = entrypoint.source_label();

    for spec in entrypoint.args {
        if seen_rust_names.insert(spec.rust_name, ()).is_some() {
            return Err(ClurpError::Registry(format!(
                "command '{}' at {} declares '{}' more than once",
                command_name,
                source_label,
                spec.rust_name,
            )));
        }

        if let Some(long) = spec.long {
            if seen_longs.insert(long, ()).is_some() {
                return Err(ClurpError::Registry(format!(
                    "command '{}' at {} declares --{} more than once",
                    command_name,
                    source_label,
                    long,
                )));
            }
        }

        if let Some(short) = spec.short {
            if seen_shorts.insert(short, ()).is_some() {
                return Err(ClurpError::Registry(format!(
                    "command '{}' at {} declares -{} more than once",
                    command_name,
                    source_label,
                    short,
                )));
            }
        }
    }

    let positionals = entrypoint
        .args
        .iter()
        .filter(|spec| spec.kind == ArgKind::Positional)
        .collect::<Vec<_>>();

    let mut saw_optional = false;
    let mut saw_repeated = false;

    for (index, spec) in positionals.iter().enumerate() {
        let is_optional = !spec.required || spec.default_value.is_some();

        if saw_repeated {
            return Err(ClurpError::Registry(format!(
                "command '{}' at {} has a positional after variadic '{}'",
                command_name,
                source_label,
                spec.rust_name,
            )));
        }

        if spec.repeated {
            if index + 1 != positionals.len() {
                return Err(ClurpError::Registry(format!(
                    "command '{}' at {} has variadic positional '{}' that is not last",
                    command_name,
                    source_label,
                    spec.rust_name,
                )));
            }
            saw_repeated = true;
        }

        if is_optional {
            saw_optional = true;
        } else if saw_optional {
            return Err(ClurpError::Registry(format!(
                "command '{}' at {} has required positional '{}' after an optional positional",
                command_name,
                source_label,
                spec.rust_name,
            )));
        }
    }

    Ok(())
}

fn join_segments(segments: &[&str]) -> String {
    segments.join(" ")
}

fn matches_path(path: &[&str], args: &[String]) -> bool {
    args.len() >= path.len() && path.iter().zip(args).all(|(left, right)| *left == right)
}
