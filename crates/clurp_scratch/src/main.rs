use std::path::PathBuf;

use clurp::{clurp, clurpflex, dispatch_env, registry, ExitStatus, Result};

#[clurpflex(about = "Copy files")]
fn cp(src: PathBuf, dst: PathBuf, force: bool) -> Result<()> {
    println!("cp src={src:?} dst={dst:?} force={force}");
    Ok(())
}

#[clurpflex(path = "admin sync", about = "Sync admin data")]
fn admin_sync(
    #[arg(long, help = "Optional item limit")] limit: Option<u32>,
    #[arg(help = "Files to process")] files: Vec<PathBuf>,
    dry_run: bool,
) -> Result<ExitStatus> {
    println!("admin sync limit={limit:?} files={files:?} dry_run={dry_run}");
    Ok(ExitStatus::success())
}

#[clurp]
fn foo() -> Result<ExitStatus> {
    println!("foo");
    Ok(ExitStatus::success())
}

mod nested {
    use super::*;
    #[clurp]
    fn foo() -> Result<ExitStatus> {
        println!("foo");
        Ok(ExitStatus::success())
    }
}

#[clurp]
fn bar(a: i32, b: f64, c: String) -> Result<ExitStatus> {
    println!("bar a={a} b={b} c={c}");
    Ok(ExitStatus::success())
}
#[clurp]
fn foo_bar(a: i32, b: f64, c: String) -> Result<ExitStatus> {
    println!("foo_bar a={a} b={b} c={c}");
    Ok(ExitStatus::success())
}

mod poop {
    use super::*;
    #[clurp]
    fn bara(a: i32, b: f64, c: String) -> Result<ExitStatus> {
        println!("bar a={a} b={b} c={c}");
        Ok(ExitStatus::success())
    }
}

#[clurp]
fn barwhat(a: i32, b: bool, c: String) -> Result<ExitStatus> {
    println!("barwhat a={a} b={b} c={c}");
    Ok(ExitStatus::success())
}

#[clurpflex(
    path = "debug registry",
    about = "Dump the full registered command registry"
)]
fn debug_registry() -> Result<ExitStatus> {
    for entry in registry()?.entries() {
        let aliases = if entry.aliases.is_empty() {
            String::from("<none>")
        } else {
            entry.aliases.join(", ")
        };

        println!("command: {}", entry.command_name());
        println!("  source: {}", entry.source_label());
        println!("  mode: {:?}", entry.mode);
        println!("  aliases: {aliases}");
        println!("  hidden: {}", entry.hidden);
        println!("  about: {}", entry.help.unwrap_or("<none>"));
        println!("  args:");

        for arg in entry.args {
            println!(
                "    - rust={} cli={} kind={:?} short={:?} long={:?} required={} repeated={} default={:?} env={:?}",
                arg.rust_name,
                arg.cli_name,
                arg.kind,
                arg.short,
                arg.long,
                arg.required,
                arg.repeated,
                arg.default_value,
                arg.env,
            );
        }
    }

    Ok(ExitStatus::success())
}

fn main() {
    match dispatch_env() {
        Ok(status) => std::process::exit(status.exit_code()),
        Err(err) => {
            eprintln!("{err}");
            std::process::exit(1);
        }
    }
}
