//! Check 4, rust-i18n 4.2.4: can a dependent crate override keys of a
//! dependency, how does fallback behave, and what happens at compile time?
//!
//! `cargo +stable run -p rust-i18n-app`
//!
//! Source facts the lines below exercise (rust-i18n-macro 4.2.4 `generate_code`,
//! rust-i18n 4.2.4 `extend!`):
//! * every crate calling `i18n!` gets a private table, a `OnceLock` extension
//!   slot and a public `_rust_i18n_extend`, which `assert!`s that the slot was
//!   empty;
//! * `_rust_i18n_try_translate` asks the extension, then the own table, for
//!   the locale, then for each shorter locale (`en-GB` -> `en`), then for the
//!   `fallback` locales.
#![forbid(unsafe_code)]

use std::cell::Cell;
use std::fmt::Display;
use std::panic;

use rust_i18n_blog as blog;

rust_i18n::i18n!("locales");

thread_local! {
    static FAILURES: Cell<u32> = const { Cell::new(0) };
}

fn check(id: &str, ok: bool, detail: impl Display) {
    if !ok {
        FAILURES.with(|f| f.set(f.get() + 1));
    }
    println!("{} {id}: {detail}", if ok { "PASS" } else { "FAIL" });
}

fn result(id: &str, detail: impl Display) {
    println!("RESULT {id}: {detail}");
}

fn main() {
    let before = (blog::read_more("en"), blog::empty("en"));

    // The app extends the blog: its `rust_i18n_blog.*` keys go in front.
    rust_i18n::extend!(rust_i18n_blog);

    let after = blog::empty("en");
    check(
        "4c.extend-overrides-dependency-keys",
        before.1 == "No posts yet" && after == "Nothing here yet. Write the first post!",
        format!("the blog's own t!(\"blog.empty\"): before extend! {:?}, after {after:?}", before.1),
    );
    let gb = (blog::read_more("en-GB"), blog::comments("en-GB", 3));
    check(
        "4c.fallback.en-GB",
        gb == ("Carry on reading".into(), "3 comments".into()),
        format!("en-GB read_more={:?} (app en-GB), comments(3)={:?} (blog en via en-GB -> en)", gb.0, gb.1),
    );
    let de = (blog::read_more("de"), blog::empty("de"));
    check(
        "4c.fallback.de",
        de == ("Weiterlesen".into(), "Nothing here yet. Write the first post!".into()),
        format!(
            "de read_more={:?} (blog de; no shadowing), empty={:?} (missing in de -> fallback en, \
             where the extension answers first)",
            de.0, de.1
        ),
    );

    // A second crate (the theme) wants to override blog keys too.
    let previous_hook = panic::take_hook();
    panic::set_hook(Box::new(|_| {}));
    let theme = panic::catch_unwind(rust_i18n_theme::install);
    panic::set_hook(previous_hook);
    let message = match &theme {
        Ok(()) => "no panic".to_owned(),
        Err(payload) => payload
            .downcast_ref::<String>()
            .cloned()
            .or_else(|| payload.downcast_ref::<&str>().map(|s| (*s).to_owned()))
            .unwrap_or_default(),
    };
    check(
        "4c.one-extension-per-crate",
        theme.is_err() && message.contains("already been extended") && blog::read_more("en") == "Read more",
        format!(
            "theme's extend!(rust_i18n_blog) after the app's: {message:?}; blog read_more still {:?}",
            blog::read_more("en")
        ),
    );

    let plural = (blog::comments("en", 1), blog::comments("en", 3));
    result(
        "4c.no-plural-rules",
        format!("comments(1)={:?} comments(3)={:?} (plain %{{count}} substitution)", plural.0, plural.1),
    );
    result(
        "4c.no-references",
        format!(
            "title(en, brand=\"Journal\")={:?}: a shared term has to be passed as an argument by every caller",
            blog::title("en", "Journal")
        ),
    );
    result("4c.missing-key", format!("t!(\"blog.nope\") = {:?} (the key itself; no compile-time check)", blog::missing("en")));

    rust_i18n::set_locale("de");
    let global = blog::read_more_current();
    rust_i18n::set_locale("en");
    check(
        "4c.process-wide-locale",
        global == "Weiterlesen" && blog::read_more_current() == "Read more",
        format!("t! without locale follows rust_i18n::set_locale (one global): de -> {global:?}"),
    );

    result(
        "4c.model",
        "per-key override across crates with rust_i18n::extend!(dep): the dependency's own t! consults one \
         extension (keys namespaced by the dependency's crate name) before its table, per locale step, so a \
         lower-level locale is not shadowed; only one extender per dependency, so feature < theme < app needs \
         the app to merge the theme's overrides itself; YAML parsed by the proc macro at compile time (syntax \
         errors are compile errors, unknown keys are not) without telling cargo, so editing or adding a \
         locale file leaves the binary stale until the crate recompiles for another reason, unless a build \
         script prints cargo::rerun-if-changed for the directory (probe -- fail / rebuild); tables built on \
         first use; flat strings with %{} substitution",
    );

    let failures = FAILURES.with(Cell::get);
    println!("SUMMARY: {failures} failure(s)");
    if failures > 0 {
        std::process::exit(1);
    }
}
