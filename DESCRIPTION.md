> **Note** This is very much under active development and in preview stage.

# Introduction

The Command Line Unholy Reflection Parser (`clurp`) is intended to be a lower boilerplate sub-command dispatch tool that replaces  abuse of `#[test]` in low stakes / rapid prototyping / experimental / non-production code or similar situations.

For anything that is remotely important, it is almost certainly better to use `clap`, `structopt`, `argh` or other mature CLI libraries.

The idea is to call a dispatch function from your `main.rs`, decorate functions with `#[clurp]` and it will automatically dispatch, using the first argument to find the relevant function, and binding remaining arguments to function parameters where applicable.

IDE tooling is also underway. Current prototype is a Visual Studio Code Extension that provides Code Lens launchers similar in spirit to what `rust-analyzer` provides for `#[test]`, but this may change

# Quickstart

```rust
use clurp::*;

fn main() {
    let ret: clurp::ClurpResult = clurp::dispatch();
    let ret: Result<clurp::Value, clurp::Error> = ret;
    ret.print_ok_err_help();
}

/// call me with `cargo run -- quickstart1`
#[clurp]
fn quickstart1() {
    println!("foo called!");
}

/// call me with the following:
/// `cargo run -- quickstart2 hello_world --b 123 --c --no-d 12.34 45.67 89.10`
/// `cargo run -- quickstart2 hello_world`
#[clurp]
fn quickstart2(a: String, b: Option<i64>, c: bool, d: Option<bool>, e : Vec<f64>) {
    
}

/// add more functions as needed
```

The good news: No central registration, no manual command tree.

The bad news: You are probably blursed.

# Example

See `scratch/src/bin/example.rs` for more examples that attempt to incrementally explain it.

# Implementation Notes

- Proc Macro to parse function signatures decorated with `#[clurp]`
- Collect functions and arguments into internal data structures registered with `inventory` crate
- In built dispatch and print (opinionated):
    - `clurp::dispatch()` will gather args dispatch appropriately
    - `clurp::Print::print_ok_err_help()` on returned result will attempt to print output, errors or help information
- Write your own dispatch/handlers as desired
    - `clurp::get_cmds()` will return `Vec<&'static ClurpCommand>`
    - `ClurpCommand` exposes a `fn(argv: &[String]) -> ClurpResult`

# Notes

## Parameter -> Argument Translation Logic

Each function parameter can be thought of as being processed via below logic:

- `foo: bool` becomes a flag, and `--foo` and `--no-foo` arguments will be accepted. If none are specified, defaults to `false`. 
- `foo: Option<bool>` similar to above, but default is `None`
- `foo: Option<T>` becomes a named option. If `--foo asdf` is passed then `asdf` will be parsed to `T`
- `foo: Vec<T>` is a variadic
    - if `--foo asdf` is passed then `asdf` will be parsed to `T` and added to `foo`
    - if `foo` is the final function parameter, then it will act as a sink for all further positionals
- `foo: T` becomes a positional argument

Duplicate flag arguments for non-variadics take a left-to-right-last-argument wins policy (ie --no-foo and then --foo means foo applies)

## Notes on Variadics

Named variadics are one value per occurrence. i.e. `main --foo asdf --foo qwer --foo zxcv` .

If a `Vec<T>` is the last function parameter, it will accept arguments by flag or as a positional drain.

## Sentinel Token

Any token starting with `--` is never positional unless after the `--` sentinel. (author note: I believe the above is consistent with most ecosystem conventions but please let me know if not)

For channel overlap, the final parameter Vec is constructed by a left-to-right parse of the arguments.

# Why not just keep abusing `#[test]` instead?

Probably no good reason, but it was motivated by some tiny papercuts I experienced:

## Unused Imports

```rust
use std::cmp::min;

#[test]
fn foo() {
    assert_eq!(min(1, 2), 1);
}
```

Run `cargo check` on this and you'll be told:

```
warning: unused import: `std::cmp::min`
 --> src\lib.rs:1:5
  |
1 | use std::cmp::min;
  |     ^^^^^^^^^^^^^
  |
  = note: `#[warn(unused_imports)]` (part of `#[warn(unused)]`) on by default
  ```

If you remove it, your tests won't work.

Infact, if you run `cargo check --tests` on this, you'll be told the same thing. And if you remove it and then repeat the check, you'll get a cannot find function `min` error! The reasons for this are explainable, but certainly counterintuitive for the beginner, and a pain when you're trying to cleanup your unused imports.

## Test runner syntax

Often found myself running something of the shape:

`cargo test --package <package> --bin <bin> -- <test name> --exact --nocapture --include-ignored`

It was a bit tedious to have to remember that each time (Visual Studio Code + rust-analyzer really helped)


# TODO / Backlog

- async - how can we best handle?
- ~result types - how can we best handle?~
- parsing for custom types?
- naming collisions (e.g. duplicate fn names in different module path)
- integer flag mechanism?
- Vec<bool> is untested, probably parses bools
- catch nested fns (not sure if proc macro can do this?)
- #[clurpmain] for a single function dispatch
- short flags not yet supported
- Output/error  message quality and formatting are still under active improvement.
- still lots of clippy/fmt warnings”
- incorporate /// documentation comments

## Argument Naming Collision Resolution

**TODO** Compile time error? Or run-time error if --no-a is called
```rust
#[clurp]
fn collision(a : bool, no_a : bool) {
    // ...
}
```

## Subcommand Naming Collision Resolution

**TODO** How to handle this? Can probably only run-time error.

```rust
#[clurp]
fn collision(a : bool, no_a : bool) {
}

mod foo {
    #[clurp]
    fn collision(a : bool, no_a : bool) {
    }
}
```

## Test Backlog

- parser sentinel behavior: `example6 1 2.3 -- --zxcv aaa` should treat `--zxcv` as positional after `--`
- extra positional without trailing variadic: `example2 1 2.3 hello extra` should return unknown positional
- missing required positional: `example2 1 2.3` should return missing positional for `zxcv`
- named option missing value: `example8 123 --bnm` should fail predictably (currently unknown option)
- unknown named option: `example8 123 --wat 9` should return unknown option
- negated non-bool option: `example8 123 --no-bnm` should return unknown option
- repeated bool flags should be last-wins: `example3 --asdf --no-asdf`
- repeated `Option<bool>` flags should be last-wins: `example4 --asdf --no-asdf`
- positional parse error: `example2 nope 2.3 hi` should return parse error
- named parse error: `example8 123 --bnm not-a-float` should return parse error
- non-final variadic must be named: `example7 aaa 1` should not silently bind `aaa` to `zxcv`
- trailing variadic greediness: `example6 1 2.3 a b c` should capture all trailing positionals into `zxcv`
- add explicit test for current `--no-<name>` collision behavior (for `a` and `no_a`)

## Compile-Time Macro Backlog

- reject generic command functions
- reject methods with `self`
- reject non-ident patterns in parameters
- reject unsupported parameter types (tuple/reference/non-simple path)

## Unknowns

- investigate cross-crate behaviour. Maybe a reasonable limitation is same as inventory (for it's collect! it says this collect! call must be in the same crate that defines the plugin type.)
- todo god knows what happens to fn defined inside fns (with regards to scope)
- usual limitations of proc macros (type aliases - what else?)