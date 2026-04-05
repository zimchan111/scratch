- Functions currently need to return a clurp::Result<T> which is a std::result::Result<T, ClurpError> - would like to let user be flexible and return nothing, or any type of result. Maybe additional value add for an anyhow::Result

    e.g.
    ```
    use clurp::{clurp, clurpflex, dispatch_env, registry, ExitStatus, Result};
    #[clurp]
    fn foo() -> Result<ExitStatus> {
        println!("foo");
        Ok(ExitStatus::success())
    }
    ```

    It currently HAS to return `Result<ExitStatus>`. That's no fun. Would be nice to make it like #[test]

- Collisions
    Defining multiple functions that 'collide' (ie would be invoked by the same name) results fail-fast. This is good, but could be a mess if there are lot of functions from all over the place and you just want it to WORK, damnit (maybe you want to write your own dispatcher?)

    e.g.
    ```
    use clurp::{clurp, clurpflex, dispatch_env, registry, ExitStatus, Result};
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

    fn main() {
        match dispatch_env() {
            Ok(status) => std::process::exit(status.exit_code()),
            Err(err) => {
                eprintln!("{err}");
                std::process::exit(1);
            }
        }
    }
    ```

    Will error with something like this:

    registry error: duplicate command path 'foo' declared at crates\clurp_scratch\src\main.rs:22 (clurp_scratch) and crates\clurp_scratch\src\main.rs:30 (clurp_scratch::nested)

