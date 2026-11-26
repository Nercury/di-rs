//! The section 4.1 snippet (as in h_provides_tuple_snippet) with `Mailer` registered twice,
//! `(Mailer, (Config, (Mailer, ())))`: resolving `Mailer` is ambiguous because both positions
//! match. Stable 1.100 and nightly 1.102 both report a plain E0283 "type annotations needed"
//! ("cannot infer type of the type parameter `I`") without the custom `on_unimplemented` text;
//! the ambiguity note lists both impls, including the one marked
//! `#[diagnostic::do_not_recommend]`. Resolving `Config`, registered once, compiles, and so does
//! `Mailer` registered once (h_provides_tuple_snippet_control).
//@ type: lib
//@ stable: error[E0283] "type annotations needed" "cannot infer type of the type parameter `I` declared on the function `resolve`" "multiple `impl`s satisfying `(Mailer, (Config, (Mailer, ()))): Provides<Mailer, _>` found" "impl<T, H, Tail: Provides<T, I>, I> Provides<T, There<I>> for (H, Tail) {}" "aborting due to 1 previous error" !"cannot provide"
//@ nightly: error[E0283] "type annotations needed" "cannot infer type of the type parameter `I` declared on the function `resolve`" "multiple `impl`s satisfying `(Mailer, (Config, (Mailer, ()))): Provides<Mailer, _>` found" "aborting due to 1 previous error" !"cannot provide"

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

// Usage: `Mailer` is registered twice, `Config` once.
pub struct Config;
pub struct Mailer;

pub fn resolve<T, I, R: Provides<T, I>>(_registry: &R) {}

pub fn wire() {
    let registry = (Mailer, (Config, (Mailer, ())));
    resolve::<Config, _, _>(&registry);
    resolve::<Mailer, _, _>(&registry);
}
