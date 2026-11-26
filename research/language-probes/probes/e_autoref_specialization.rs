//! The stable autoref-specialization trick picks "clone if `T: Clone`, else `Arc`" at a call
//! site where the type is concrete (a macro expanding `(&Probe(v)).share_kind()`), but inside
//! generic code (`fn f<T>`) it always takes the fallback, because method resolution only sees
//! the bounds the generic function declares. A DI library therefore cannot use it inside its own
//! generic `register<T>()`; only user-facing macros at concrete types can.
//@ type: bin
//@ run
//@ stable: ok
//@ nightly: ok

struct Probe<T>(T);

/// Preferred: found at the by-value step of method lookup when `T: Clone`.
trait ViaClone {
    fn share_kind(&self) -> &'static str;
}

impl<T: Clone> ViaClone for Probe<T> {
    fn share_kind(&self) -> &'static str {
        "clone"
    }
}

/// Fallback: found one autoref step later, for any `T`.
trait ViaArc {
    fn share_kind(&self) -> &'static str;
}

impl<T> ViaArc for &Probe<T> {
    fn share_kind(&self) -> &'static str {
        "wrap in Arc"
    }
}

macro_rules! share_kind {
    ($value:expr) => {
        (&Probe($value)).share_kind()
    };
}

fn share_kind_generic<T>(value: T) -> &'static str {
    share_kind!(value)
}

fn share_kind_generic_clone<T: Clone>(value: T) -> &'static str {
    share_kind!(value)
}

struct Connection;

fn main() {
    let concrete = (share_kind!(String::new()), share_kind!(Connection));
    let generic = (share_kind_generic(String::new()), share_kind_generic(Connection));
    let bounded = share_kind_generic_clone(String::new());
    assert_eq!(concrete, ("clone", "wrap in Arc"));
    assert_eq!(generic, ("wrap in Arc", "wrap in Arc"));
    assert_eq!(bounded, "clone");
    println!("RESULT concrete call site: String -> {}, Connection -> {}", concrete.0, concrete.1);
    println!("RESULT inside fn f<T>: String -> {}, Connection -> {}", generic.0, generic.1);
    println!("RESULT inside fn f<T: Clone>: String -> {bounded}");
}
