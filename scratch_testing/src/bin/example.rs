use clurp::*;

fn main() {
    let ret: clurp::ClurpResult = clurp::dispatch();
    let ret: Result<clurp::Value, clurp::Error> = ret;
    ret.print_ok_err_help();
}

/// call this with `cargo run --bin example -- example1`
#[clurp]
fn example1() {
    println!("foo()");
}

/// pure positionals
/// example: `cargo run --bin example -- example2 1 23.45 hello_world`
#[clurp]
fn example2(asdf: i64, qwer: f64, zxcv: String) {
    println!("example2({}, {}, {})", asdf, qwer, zxcv);
}

/// snake-case equivalence for parameter names
/// `cargo run --bin example -- example2b --foo-bar 1`
/// `cargo run --bin example -- example2b --foo_bar 1`
#[clurp]
fn example2b(foo_bar: Option<i32>) {
    println!("example2b({:?})", foo_bar);
}

/// flags, default to false
/// `cargo run --bin example -- example3`
/// `cargo run --bin example -- example3 --asdf`
/// `cargo run --bin example -- example3 --no-asdf`
#[clurp]
fn example3(asdf: bool) {
    println!("example3(asdf: {})", asdf);
}

/// flags, default to None
/// `cargo run --bin example -- example4`
/// `cargo run --bin example -- example4 --asdf`
/// `cargo run --bin example -- example4 --no-asdf`
#[clurp]
fn example4(asdf: Option<bool>) {
    println!("example4({:?})", asdf);
}

/// variadics
/// `cargo run --bin example -- example5 aaa bbb ccc`
/// `cargo run --bin example -- example5 --asdf aaa --asdf bbb --asdf ccc`
/// `cargo run --bin example -- example5 aaa --asdf bbb ccc`
#[clurp]
fn example5(asdf: Vec<String>) {
    println!("example5({:?})", asdf);
}

/// variadic and positionals
/// if and only if the last parameter is Vec<T>, it will capture all remaining positionals
/// `cargo run --bin example -- example6 1 2.34 aaa bbb ccc`
/// `cargo run --bin example -- example6 1 2.34 --zxcv aaa --zxcv bbb ccc`
#[clurp]
fn example6(asdf: i32, qwer: f64, zxcv: Vec<String>) {
    println!("example6({}, {}, {:?})", asdf, qwer, zxcv);
}

/// variadic and positionals
/// for variadics that are not the last parameter, they can only be provided via --flag syntax
/// `cargo run --bin example -- example7 --zxcv aaa 1 --zxcv bbb`
#[clurp]
fn example7(zxcv: Vec<String>, asdf: i32) {
    println!("example7({}, {:?})", asdf, zxcv);
}

/// putting it all together
/// `cargo run --bin example -- example8 --asdf aaa --asdf bbb --zxcv --tyui --no-tyui 123 --bnm 12.34 --qwer qqq --qwer rrr`
/// `cargo run --bin example -- example8 123`
#[clurp]
fn example8(
    asdf: Vec<String>,
    zxcv: bool,
    tyui: Option<bool>,
    ghjk: i32,
    bnm: Option<f64>,
    qwer: Vec<String>
) {
    println!("example8({:?}, {}, {:?}, {}, {:?}, {:?})", asdf, zxcv, tyui, ghjk, bnm, qwer);
}

/// returning Result<T, E> where T: Value, E: IntoClurpError is supported
/// Value contains primitives and some escape hatches
/// Error contains variants for clurp dispatch errors, and Box<dyn Error + Send + Sync + 'static>, similar in spirit to anyhow etc
/// `cargo run --bin example -- example9 4`
/// Output: Output: 16
/// `cargo run --bin example -- example9 5`
/// Output: Error: BoxedError(BoxedError(Custom { kind: Other, error: "num must be odd" }))
#[clurp]
fn example9(num : i32 ) -> std::result::Result<i32, std::io::Error> {
    if num % 2 == 0 {
        Ok(num * num)
    } else {
        Err(std::io::Error::new(std::io::ErrorKind::Other, "num must be odd"))
    }
}

/// can return primitive types, but need to use explicit types
/// (mainly due to trait coherence issues)
/// `cargo run --bin example -- example10 4`
/// Output: 4 is even
/// `cargo run --bin example -- example10 5`
/// Output: Value(5 is odd)
#[clurp]
fn example10(num : i32) -> std::result::Result<String, clurp::Value> {
    if num % 2 == 0 {
        Ok(format!("{} is even", num))
    } else {
        Err(clurp::Value::String(format!("{} is odd", num)))
    }
}
