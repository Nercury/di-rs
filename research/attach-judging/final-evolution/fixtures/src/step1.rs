//! The unchanged build under test: its locked registry cannot be shared with another thread.

use std::sync::{Arc, OnceLock};

use di::{Builder, Registry};

fn registry() -> Registry {
    let mut builder = Builder::new();
    builder.attach(|_, number: &mut u32| *number += 1);
    builder.build()
}

/// A registry in an `Arc`, used on another thread.
fn step1_registry_shared() {
    let shared = Arc::new(registry());
    let other = Arc::clone(&shared);
    #[cfg(not(feature = "step1_registry_shared"))]
    let used = move || *other.cx().create(1u32);
    #[cfg(feature = "step1_registry_shared")]
    let used = std::thread::spawn(move || *other.cx().create(1u32));
}

/// A registry in a static.
fn step1_registry_static() {
    #[cfg(not(feature = "step1_registry_static"))]
    thread_local!(static REGISTRY: OnceLock<Registry> = const { OnceLock::new() });
    #[cfg(feature = "step1_registry_static")]
    static REGISTRY: OnceLock<Registry> = OnceLock::new();
}

/// A parent is found by its `TypeId`, so it is `'static`: a parent that borrows cannot be
/// created through the registry. Borrowed data reaches mods through event arguments instead.
fn step1_borrowed_parent(registry: &Registry, text: &str) {
    struct View<'a>(&'a str);
    #[cfg(not(feature = "step1_borrowed_parent"))]
    let scope = registry.cx().create(text.to_string());
    #[cfg(feature = "step1_borrowed_parent")]
    let scope = registry.cx().create(View(text));
}
