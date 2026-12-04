//! Compile-time assertion helpers used by `assertions.rs` and by compile-check fixtures.
//! Hand-written instead of the `static_assertions` crate (1.1.0, last released 2019); the negative
//! form uses the same trick as its `assert_not_impl_any!`.

/// Compiles only when `T: Send`. Usable in `const` items, so the check runs on every build.
pub const fn assert_send<T: ?Sized + Send>() {}

/// Compiles only when `T: Sync`.
pub const fn assert_sync<T: ?Sized + Sync>() {}

/// Compiles only when `$t` does NOT implement `$trait`. If it did, both blanket impls of
/// `AmbiguousIfImpl` would apply to `$t`, and the `_` below could not be inferred (error E0283).
/// The `check3_not_impl_trick.rs` compile check shows it rejects a type that does implement it.
macro_rules! assert_not_impl {
    ($t:ty: $tr:path) => {
        const _: fn() = || {
            trait AmbiguousIfImpl<A> {
                fn some_item() {}
            }
            impl<T: ?Sized> AmbiguousIfImpl<()> for T {}
            #[allow(dead_code)]
            struct Invalid;
            impl<T: ?Sized + $tr> AmbiguousIfImpl<Invalid> for T {}
            let _ = <$t as AmbiguousIfImpl<_>>::some_item;
        };
    };
}
