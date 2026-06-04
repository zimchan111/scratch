use clurp::*;

/// The Command Line Unholy Reflection Parser (`clurp`)
/// A low-boilerplate sub-command dispatch tool designed to reduce #[test] abuse
/// 
/// Call `clurp::dispatch()` from `main()`, and defining new subcommands are as easy as adding
/// `#[clurp]` to a function.
/// The first argument picks the function, the rest are passed to it.
/// Flags and variadics are supported.
/// 
/// The good news: no central registration, no manual command tree, low boilerplate.
/// The bad news: no central registration, no manual command tree. You are probably blursed.
/// 
/// Should only be used for Use this for low stakes / rapid prototyping / experimental / 
/// non-production code or similar. For anything that is remotely important, it is almost
/// certainly better to use `clap`, `structopt`, `argh` or other mature CLI libraries.

fn main() {
    let ret: clurp::ClurpResult = clurp::dispatch();
    let ret: Result<clurp::Value, clurp::Error> = ret;
    ret.print_ok_err_help();
}

/// call me with `cargo run -- quickstart1`
#[clurp]
fn quickstart1() {
    println!("quickstart1() called!");
}

/// call me with the following:
/// `cargo run -- quickstart2 hello_world --b 123 --c --no-d 12.34 45.67 89.10`
/// `cargo run -- quickstart2 hello_world`
#[clurp]
fn quickstart2(a: String, b: Option<i64>, c: bool, d: Option<bool>, e : Vec<f64>) -> Result<String, std::io::Error> {
    Ok(format!("quickstart2({}, {:?}, {}, {:?}, {:?}) called!", a, b, c, d, e))
}