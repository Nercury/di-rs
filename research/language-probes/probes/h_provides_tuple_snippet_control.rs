//! Control for h_provides_tuple_snippet and h_provides_tuple_snippet_duplicate: the section 4.1
//! snippet, verbatim, with `Mailer` registered exactly once, `(Config, (Database, (Mailer, ())))`.
//! Resolving `Database` and `Mailer` (two levels deep, through the `do_not_recommend` impl)
//! compiles on stable 1.100 and nightly 1.102 without any diagnostic, so the snippet works as
//! written and the errors of the two siblings come from the registry contents alone.
//@ type: lib
//@ stable: ok !"warning"
//@ nightly: ok !"warning"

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

// Usage: `Database` and `Mailer` are registered once each.
pub struct Config;
pub struct Database;
pub struct Mailer;

pub fn resolve<T, I, R: Provides<T, I>>(_registry: &R) {}

pub fn wire() {
    let registry = (Config, (Database, (Mailer, ())));
    resolve::<Database, _, _>(&registry);
    resolve::<Mailer, _, _>(&registry);
}
