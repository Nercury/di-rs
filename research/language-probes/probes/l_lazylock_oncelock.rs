//! Lazy singletons without external crates on stable: `LazyLock` (1.80) and `OnceLock` (1.70),
//! plus `LazyLock::get` / `force_mut` (1.94) to observe or mutate without forcing twice, and
//! `LazyLock::from(value)` (1.96) for an already-initialized cell.
//@ type: bin
//@ run
//@ stable: ok
//@ nightly: ok

use std::sync::{LazyLock, OnceLock};

static CONFIG: LazyLock<String> = LazyLock::new(|| String::from("from-env"));
static REGISTRY: OnceLock<Vec<&'static str>> = OnceLock::new();

fn main() {
    let before = LazyLock::get(&CONFIG).is_some();
    let config: &String = &CONFIG;
    let after = LazyLock::get(&CONFIG).is_some();
    let entries = REGISTRY.get_or_init(|| vec!["database", "mailer"]);

    let mut counter = LazyLock::new(|| 1u32);
    *LazyLock::force_mut(&mut counter) += 1;
    let ready: LazyLock<u32> = LazyLock::from(5);

    assert!(!before && after);
    assert_eq!((*counter, LazyLock::get(&ready).copied()), (2, Some(5)));
    println!("RESULT LazyLock::get before/after first use: {before}/{after}; value = {config}");
    println!("RESULT OnceLock::get_or_init -> {entries:?}");
    println!("RESULT LazyLock::force_mut -> {}; LazyLock::from(5) is initialized: {:?}", *counter, LazyLock::get(&ready));
}
