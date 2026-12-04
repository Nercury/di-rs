//! The four cases of a second child of one type, on the scratch copy of `di` that
//! `suggestion.sh` patches: copied into that copy's `tests` directory and run there.

mod common;

use common::panic_of;
use di::Builder;

struct Tag(#[allow(dead_code)] u32);

/// A mod crate's registration, as the crate docs recommend it.
#[track_caller]
fn register(builder: &mut Builder) {
    builder.attach(|_, _: &mut u32| Tag(1));
}

/// Another crate that attaches the same type.
#[track_caller]
fn register_other(builder: &mut Builder) {
    builder.attach(|_, _: &mut u32| Tag(2));
}

/// One registration function with the same child type in two places.
#[track_caller]
fn register_with_a_slip(builder: &mut Builder) {
    builder.attach(|_, _: &mut u32| Tag(3));
    builder.attach(|_, _: &mut u32| Tag(4));
}

fn message(f: impl FnOnce()) -> String {
    panic_of(f).expect("a panic").0
}

#[test]
fn one_registration_that_ran_twice_from_two_lines_is_told_to_run_once() {
    let mut builder = Builder::new();
    register(&mut builder);
    let twice = message(|| register(&mut builder));
    assert!(twice.contains(": first at ") && twice.contains(", again at "), "{twice}");
    assert!(twice.ends_with("both by the same registration, which ran twice: run it once"), "{twice}");
}

#[test]
fn two_registrations_of_one_type_are_told_to_attach_types_of_their_own() {
    let mut builder = Builder::new();
    register(&mut builder);
    let other = message(|| register_other(&mut builder));
    assert!(other.contains(": first at ") && other.contains(", again at "), "{other}");
    assert!(other.ends_with("so every mod attaches a type of its own"), "{other}");
}

#[test]
fn two_attach_calls_in_one_tracked_function_are_not_one_call_that_ran_twice() {
    let mut builder = Builder::new();
    let slip = message(|| register_with_a_slip(&mut builder));
    assert!(!slip.contains("the call ran twice"), "{slip}");
    assert!(slip.contains("two constructors in one `#[track_caller]` registration function"), "{slip}");
    assert!(slip.ends_with("so every mod attaches a type of its own"), "{slip}");
}

#[test]
fn one_registration_in_a_loop_is_one_call_that_ran_twice() {
    let mut builder = Builder::new();
    let looped = message(|| {
        for _ in 0..2 {
            register(&mut builder);
        }
    });
    assert!(looped.contains("by this same call, at ") && looped.contains("the call ran twice"), "{looped}");
}
