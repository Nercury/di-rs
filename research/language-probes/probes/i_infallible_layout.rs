//! Error-optional constructors can return `Result<T, Infallible>` at no cost: its size and
//! alignment equal `T`'s for every `T` checked, while `Result<T, ()>` needs room for a tag. Since
//! 1.82 the `Err` arm of such a result may be omitted (`let Ok(v) = r;`).
//@ type: bin
//@ run
//@ stable: ok
//@ nightly: ok

use std::any::Any;
use std::convert::Infallible;
use std::mem::{align_of, size_of};

macro_rules! row {
    ($t:ty) => {{
        let same = size_of::<Result<$t, Infallible>>() == size_of::<$t>()
            && align_of::<Result<$t, Infallible>>() == align_of::<$t>();
        assert!(same, "Result<{}, Infallible> differs from the plain type", stringify!($t));
        println!(
            "RESULT {:<14} size {:>2} | Result<_, Infallible> {:>2} | Result<_, ()> {:>2}",
            stringify!($t),
            size_of::<$t>(),
            size_of::<Result<$t, Infallible>>(),
            size_of::<Result<$t, ()>>()
        );
    }};
}

fn construct() -> Result<u64, Infallible> {
    Ok(42)
}

fn main() {
    row!(u8);
    row!(u64);
    row!(String);
    row!(Box<dyn Any>);
    row!([u8; 3]);
    row!(());
    let Ok(value) = construct();
    assert_eq!(value, 42);
    println!("RESULT irrefutable `let Ok(value) = construct();` with Infallible error = {value}");
}
