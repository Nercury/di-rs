//! The tuple-based `Provides` snippet of reference/rust-language-features.md section 4.1, copied
//! exactly as written, with a registry `(Config, (Database, ()))` that lacks `Mailer`. Stable
//! 1.100 prints the custom headline "`(Config, (Database, ()))` cannot provide `Mailer`", the
//! label and the note, no "required for ..." chain, and leaks the inferred index in the help line
//! (`Provides<Mailer, There<There<_>>>`); nightly 1.102 prints `Provides<Mailer, _>` there. Both
//! also point at the non-recursive impl ("the trait `Provides<T, Here>` is implemented for
//! `(T, Tail)`"). Resolving `Database` from the same registry compiles, and no warning is
//! emitted (the attributes, trailing comma included, are well-formed; the malformed-attribute
//! lints are not silenced by `-A unused`). h_provides_tuple_snippet_control adds `Mailer` to the
//! registry and compiles.
//@ type: lib
//@ stable: error[E0277] "`(Config, (Database, ()))` cannot provide `Mailer`" "no provider for `Mailer`" "the trait `Provides<Mailer, There<There<_>>>` is not implemented for `(Config, (Database, ()))`" "providers are registered by implementing `Provides<Mailer, _>`" "the trait `Provides<T, Here>` is implemented for `(T, Tail)`" "aborting due to 1 previous error" !"required for" !"warning"
//@ nightly: error[E0277] "`(Config, (Database, ()))` cannot provide `Mailer`" "no provider for `Mailer`" "the trait `Provides<Mailer, _>` is not implemented for `(Config, (Database, ()))`" "aborting due to 1 previous error" !"required for" !"warning"

// Section 4.1 snippet, verbatim:
pub struct Here;
pub struct There<I>(I);                          // index type keeps the two impls from overlapping

#[diagnostic::on_unimplemented(
    message = "`{Self}` cannot provide `{T}`",
    label = "no provider for `{T}`",
    note = "providers are registered by implementing `Provides<{T}, _>`",
)]
pub trait Provides<T, I> {}

impl<T, Tail> Provides<T, Here> for (T, Tail) {}
#[diagnostic::do_not_recommend]                 // hide the recursive search impl from errors
impl<T, H, Tail: Provides<T, I>, I> Provides<T, There<I>> for (H, Tail) {}

// Usage: `Database` is registered, `Mailer` is not.
pub struct Config;
pub struct Database;
pub struct Mailer;

pub fn resolve<T, I, R: Provides<T, I>>(_registry: &R) {}

pub fn wire() {
    let registry = (Config, (Database, ()));
    resolve::<Database, _, _>(&registry);
    resolve::<Mailer, _, _>(&registry);
}
