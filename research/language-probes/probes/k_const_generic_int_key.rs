//! What stable const generics do allow for type-level keys: integer, `char` and `bool`
//! parameters, so two registrations of one type can be told apart by a numeric tag
//! (`Tagged<T, 1>` vs `Tagged<T, 2>`), and `_` can be inferred (stable since 1.89).
//@ type: bin
//@ run
//@ stable: ok
//@ nightly: ok

use std::any::TypeId;

struct Tagged<T, const TAG: u64>(T);

const PRIMARY: u64 = 1;
const REPLICA: u64 = 2;

fn main() {
    let primary: Tagged<&str, PRIMARY> = Tagged("primary");
    let replica = Tagged::<&str, _>("replica");
    let _: &Tagged<&str, REPLICA> = &replica;
    let distinct = TypeId::of::<Tagged<&str, PRIMARY>>() != TypeId::of::<Tagged<&str, REPLICA>>();
    assert!(distinct);
    println!("RESULT Tagged<_, 1> and Tagged<_, 2> are distinct registry keys: {distinct} ({}, {})", primary.0, replica.0);
}
