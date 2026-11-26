//! Polonius Alpha accepts the conditional-return-then-insert pattern that NLL rejects. The
//! `get_mut_or_default` example of the announcement (blog.rust-lang.org, 2026-08-04, copied
//! verbatim) returns the borrow from `map.get_mut(&key)` in one arm and inserts in the other.
//! Stable 1.100 (NLL) rejects it with two E0499 errors, at the `insert` and at the second
//! `get_mut`. Nightly 1.102 runs Polonius Alpha by default (`rustc -Z help`: "default: next") and
//! accepts it; `-Zpolonius=off`, the opt-out the post names, gives exactly the stable errors.
//@ type: bin
//@ run
//@ stable: error[E0499] "cannot borrow `*map` as mutable more than once at a time" "returning this value requires that `*map` is borrowed for `'r`" "aborting due to 2 previous errors"
//@ nightly: ok
//@ nightly[-Zpolonius=off]: error[E0499] "cannot borrow `*map` as mutable more than once at a time" "aborting due to 2 previous errors"

use std::collections::HashMap;
use std::hash::Hash;

fn get_mut_or_default<'r, K: Hash + Eq + Copy, V: Default>(
    map: &'r mut HashMap<K, V>,
    key: K,
) -> &'r mut V {
    match map.get_mut(&key) {
        Some(value) => value,
        None => {
            map.insert(key, V::default());
            map.get_mut(&key).unwrap()
        }
    }
}

fn main() {
    let mut counts: HashMap<&str, u32> = HashMap::new();
    for name in ["config", "mailer", "config"] {
        *get_mut_or_default(&mut counts, name) += 1;
    }
    assert_eq!((counts["config"], counts["mailer"]), (2, 1));
    println!("RESULT get_mut_or_default counted config = {}, mailer = {}", counts["config"], counts["mailer"]);
}
