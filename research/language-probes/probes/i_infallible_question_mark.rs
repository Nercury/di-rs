//! `?` on a `Result<T, Infallible>` (= `Result<T, !>`) inside a function returning
//! `Result<U, MyError>` does not compile unless `MyError: From<!>`: std has no blanket
//! `impl<T> From<!> for T` (it would overlap `impl<T> From<T> for T`). Error-optional APIs must
//! ask users to add that impl, or convert with `let Ok(v) = ...` / `into_ok()`.
//@ type: lib
//@ stable: error[E0277] "`?` couldn't convert the error to `MyError`"
//@ nightly: error[E0277] "`?` couldn't convert the error to `MyError`"

use std::convert::Infallible;

#[derive(Debug)]
pub struct MyError;

fn infallible_ctor() -> Result<u32, Infallible> {
    Ok(1)
}

pub fn fallible_ctor() -> Result<u32, MyError> {
    let value = infallible_ctor()?;
    Ok(value + 1)
}
