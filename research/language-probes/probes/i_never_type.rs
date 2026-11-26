//! The never type `!` is stable since 1.100, and `Infallible` is now a type alias for it. An
//! error type can implement `From<!>` so `?` forwards infallible constructor results into a
//! fallible constructor; there is no blanket `impl<T> From<!> for T` (see
//! i_infallible_question_mark). `Result<T, !>` has the size of `T`.
//@ type: bin
//@ run
//@ stable: ok
//@ nightly: ok

use std::any::TypeId;
use std::convert::Infallible;
use std::mem::size_of;

#[derive(Debug)]
struct ConfigError;

impl From<!> for ConfigError {
    fn from(never: !) -> Self {
        never
    }
}

fn infallible_ctor() -> Result<u32, !> {
    Ok(7)
}

fn fallible_ctor() -> Result<u32, ConfigError> {
    let base = infallible_ctor()?;
    Ok(base + 1)
}

fn main() {
    let Ok(base) = infallible_ctor();
    let alias_is_never = TypeId::of::<Infallible>() == TypeId::of::<!>();
    let sizes = (size_of::<Result<u32, !>>(), size_of::<u32>());
    assert_eq!(fallible_ctor().unwrap(), 8);
    assert!(alias_is_never);
    assert_eq!(sizes.0, sizes.1);
    println!("RESULT `let Ok(base) = infallible_ctor();` -> {base}; `?` into ConfigError via From<!> -> {:?}", fallible_ctor());
    println!("RESULT TypeId::of::<Infallible>() == TypeId::of::<!>() -> {alias_is_never}");
    println!("RESULT size_of Result<u32, !> = {}, u32 = {}", sizes.0, sizes.1);
}
