//! Check 4, fluent-templates 0.15.1: can an app override the messages of a
//! dependency that ships a `static_loader!`, how does fallback behave, and
//! what happens at compile time versus runtime?
//!
//! `cargo +stable run -p fluent-templates-app`
//!
//! Source facts the lines below exercise (fluent-templates 0.15.1):
//! * `loader.rs` `create_bundle` adds every resource of a locale with
//!   `add_resource(..).expect(..)`: two files of one loader defining the same
//!   id panic on first use; there is no overriding inside a loader.
//! * `MultiLoader::lookup_complete` returns the first loader's
//!   `try_lookup_complete`, and each `StaticLoader` already falls back to its
//!   own `fallback_language` before the next loader is asked.
//! * `shared::lookup_single_language` treats any formatting error as "not
//!   found" and moves on to the next language.
#![forbid(unsafe_code)]

use std::borrow::Cow;
use std::cell::Cell;
use std::collections::HashMap;
use std::fmt::Display;
use std::panic;
use std::sync::LazyLock;

use fluent_templates::fluent_bundle::{FluentResource, FluentValue};
use fluent_templates::{LanguageIdentifier, Loader, MultiLoader, langid, static_loader};
use fluent_templates_blog as blog;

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

static_loader! {
    // The app's own loader: overrides of blog ids, one new message, en-GB.
    static APP = {
        locales: "./locales",
        fallback_language: "en",
        customise: |bundle| bundle.set_use_isolating(false),
    };
}

static_loader! {
    // One loader whose `en` directory has two files defining `dup`.
    static DUP = {
        locales: "./locales-dup",
        fallback_language: "en",
    };
}

/// The app's `en` overrides parsed on their own, for [`REEMBEDDED`].
static APP_EN: LazyLock<FluentResource> = LazyLock::new(|| {
    FluentResource::try_new(include_str!("../locales/en/app.ftl").to_owned()).expect("parses")
});

static_loader! {
    // The blog's files embedded a second time, by the app, with the app's
    // overrides added to the `en` bundle through `customise`. This is the only
    // way to get per-key override inside one bundle; it needs the
    // dependency's source path and bypasses the dependency's own loader.
    static REEMBEDDED = {
        locales: "../../../feature-blog/locales",
        fallback_language: "en",
        customise: |bundle| {
            bundle.set_use_isolating(false);
            if bundle.locales[0] == langid!("en") {
                bundle.add_resource_overriding(&*APP_EN);
            }
        },
    };
}

fn count(n: i64) -> HashMap<Cow<'static, str>, FluentValue<'static>> {
    HashMap::from([(Cow::Borrowed("count"), FluentValue::from(n))])
}

fn main() {
    let (en, de, en_gb) = (langid!("en"), langid!("de"), langid!("en-GB"));
    // App first: the first loader that answers wins.
    let multi: MultiLoader = MultiLoader::from_iter([
        Box::new(&*APP) as Box<dyn Loader + Send + Sync>,
        Box::new(&*blog::LOCALES),
    ]);
    let lookup = |lang: &LanguageIdentifier, id: &str| multi.lookup(lang, id);

    let per_key = (lookup(&en, "blog-read-more"), multi.lookup_with_args(&en, "blog-comments", &count(1)));
    check(
        "4a.multiloader-overrides-per-key",
        per_key == ("Continue reading".into(), "One comment".into()),
        format!(
            "MultiLoader[app, blog] en: blog-read-more={:?} (app), blog-comments(1)={:?} (blog)",
            per_key.0, per_key.1
        ),
    );
    let de_read_more = lookup(&de, "blog-read-more");
    let blog_de = blog::LOCALES.lookup(&de, "blog-read-more");
    check(
        "4a.app-fallback-shadows-other-locales",
        de_read_more == "Continue reading" && blog_de == "Weiterlesen",
        format!(
            "de request: MultiLoader gives {de_read_more:?} (the app's en, via the app loader's own fallback) \
             although the blog has de {blog_de:?}"
        ),
    );
    let own = blog::read_more(&en);
    check(
        "4a.feature-does-not-see-override",
        own == "Read more",
        format!("the blog formatting through its own LOCALES: {own:?}"),
    );
    let title = lookup(&en, "blog-title");
    check(
        "4a.term-override-does-not-propagate",
        title == "Blog posts",
        format!("app defines -brand = Journal; blog-title via MultiLoader = {title:?} (resolved in the blog's bundle)"),
    );
    let welcome = lookup(&en, "app-welcome");
    check(
        "4a.app-message-cannot-reference-blog",
        welcome == "Unknown localization key: \"app-welcome\"",
        format!(
            "app-welcome = Welcome! Browse the {{ blog-title }}. -> {welcome:?} \
             (unresolved reference is a formatting error, which counts as not found)"
        ),
    );

    let gb = (
        multi.lookup(&en_gb, "blog-read-more"),
        multi.lookup_with_args(&en_gb, "blog-comments", &count(3)),
    );
    check(
        "4a.fallback.en-GB",
        gb == ("Carry on reading".into(), "3 comments".into()),
        format!("en-GB blog-read-more={:?} (app en-GB), blog-comments(3)={:?} (blog en)", gb.0, gb.1),
    );
    let empty = (blog::LOCALES.lookup(&de, "blog-empty"), lookup(&de, "blog-empty"));
    check(
        "4a.fallback.de-missing-key",
        empty == ("No posts yet".into(), "No posts yet".into()),
        format!("de blog-empty: blog loader {:?}, MultiLoader {:?}", empty.0, empty.1),
    );
    let missing_arg = blog::LOCALES.lookup(&de, "blog-published");
    result(
        "4a.formatting-error-is-not-found",
        format!(
            "de blog-published without $author -> {missing_arg:?}; fluent-bundle itself returns \
             \"Veröffentlicht von {{$author}}\" with an error"
        ),
    );

    // Two files of one loader with the same id: add_resource(..).expect(..).
    let previous_hook = panic::take_hook();
    panic::set_hook(Box::new(|_| {}));
    let dup = panic::catch_unwind(|| DUP.lookup(&langid!("en"), "dup"));
    panic::set_hook(previous_hook);
    let message = match &dup {
        Ok(v) => format!("no panic: {v:?}"),
        Err(payload) => payload
            .downcast_ref::<String>()
            .cloned()
            .or_else(|| payload.downcast_ref::<&str>().map(|s| (*s).to_owned()))
            .unwrap_or_default(),
    };
    check(
        "4a.duplicate-id-in-one-loader-panics",
        dup.is_err() && message.contains("Failed to add FTL resources to the bundle"),
        format!("first lookup panicked: {message:?}"),
    );

    let re = (
        REEMBEDDED.lookup(&en, "blog-read-more"),
        REEMBEDDED.lookup(&en, "blog-title"),
        REEMBEDDED.lookup(&en, "app-welcome"),
        REEMBEDDED.lookup(&de, "blog-read-more"),
    );
    check(
        "4a.reembedding-gives-one-bundle",
        re == (
            "Continue reading".into(),
            "Journal posts".into(),
            "Welcome! Browse the Journal posts.".into(),
            "Weiterlesen".into()
        ) && blog::read_more(&en) == "Read more",
        format!(
            "app's static_loader over the blog's directory + customise(add_resource_overriding): \
             en read-more={:?} title={:?} welcome={:?}, de read-more={:?}; the blog's own lookups unchanged",
            re.0, re.1, re.2, re.3
        ),
    );

    result(
        "4a.model",
        "per-key override across crates only by putting another loader in front (MultiLoader: whole-loader \
         precedence, no term/reference sharing, the front loader's default-language fallback shadows other \
         locales, the feature's own static never changes) or by re-embedding the dependency's files; the \
         locale directory is listed and each file include_str!'d when the macro expands, parsed and bundled \
         on first use (an FTL syntax error panics there; a new locale file is missed until the crate \
         recompiles: probe -- fail / rebuild); lookup renegotiates languages and returns a new String on \
         every call (cost)",
    );

    let failures = FAILURES.with(Cell::get);
    println!("SUMMARY: {failures} failure(s)");
    if failures > 0 {
        std::process::exit(1);
    }
}
