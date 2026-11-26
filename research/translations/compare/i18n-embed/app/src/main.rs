//! Check 4, i18n-embed 0.16.0: can an app override the messages of a
//! dependency that ships a `FluentLanguageLoader`, how does fallback behave,
//! and what happens at compile time versus runtime?
//!
//! `cargo +stable run -p i18n-embed-app` (rust-embed reads files from disk)
//! `cargo +stable run -p i18n-embed-app --release` (files embedded)
//!
//! Source facts the lines below exercise (i18n-embed 0.16.0, `fluent.rs`):
//! * `load_languages` turns every file `I18nAssets::get_files` returns for
//!   `<locale>/<domain>.ftl` into its own `FluentBundle` (one resource each);
//!   `AssetsMultiplexor::get_files` returns the files of its sources in order.
//! * `get_args_fluent` walks the selected languages, and within a language
//!   the bundles in source order, and formats the first that has the id.
//! * The loader keeps its state behind an `ArcSwap`, so a shared `&'static`
//!   loader can be reloaded by anyone who can name it.
#![forbid(unsafe_code)]

use std::cell::Cell;
use std::fmt::Display;

use i18n_embed::{AssetsMultiplexor, I18nAssets};
use i18n_embed_blog as blog;
use rust_embed::RustEmbed;
use unic_langid::{LanguageIdentifier, langid};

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

/// The app's files for the blog's domain: `en/blog.ftl`, `en-GB/blog.ftl`.
#[derive(RustEmbed)]
#[folder = "i18n/"]
struct AppLocalizations;

fn main() {
    result(
        "4b.rust-embed-mode",
        if cfg!(debug_assertions) {
            "debug_assertions on: rust-embed reads the .ftl files from their source directories at runtime"
        } else {
            "debug_assertions off: the .ftl files are embedded in the binary"
        },
    );
    let before = blog::read_more();

    // App sources first: within a language the first bundle with the id wins.
    let assets = AssetsMultiplexor::new([
        Box::new(AppLocalizations) as Box<dyn I18nAssets + Send + Sync>,
        Box::new(blog::Localizations),
    ]);
    let select = |langs: &[LanguageIdentifier]| -> Vec<String> {
        let selected = i18n_embed::select(&*blog::LOADER, &assets, langs).expect("select");
        selected.iter().map(ToString::to_string).collect()
    };

    let selected_en = select(&[langid!("en")]);
    let isolated = blog::comments(3);
    blog::LOADER.set_use_isolating(false);
    check(
        "4b.reload-resets-bundle-settings",
        isolated.contains('\u{2068}') && !blog::comments(3).contains('\u{2068}'),
        format!(
            "after select() the blog's set_use_isolating(false) is gone: {isolated:?}; every load builds new \
             bundles, so bundle settings must be reapplied after each load"
        ),
    );
    let after = blog::read_more();
    check(
        "4b.feature-sees-app-override",
        before == "Read more" && after == "Continue reading",
        format!(
            "the blog's own fl!(LOADER, \"blog-read-more\"): before {before:?}, after the app reloaded the blog's \
             loader with [app, blog] assets {after:?}"
        ),
    );
    let title = blog::title();
    check(
        "4b.term-override-does-not-propagate",
        title == "Blog posts",
        format!("app file defines -brand = Journal; blog-title = {title:?} (one bundle per file)"),
    );
    let welcome = blog::LOADER.get("app-welcome");
    check(
        "4b.app-message-cannot-reference-blog",
        welcome == "Welcome! Browse the {blog-title}.",
        format!("app-welcome = {welcome:?} (the reference resolves only inside the app file's bundle; error logged)"),
    );

    let selected = select(&[langid!("de")]);
    blog::LOADER.set_use_isolating(false);
    let de = (blog::read_more(), blog::LOADER.get("blog-empty"));
    check(
        "4b.no-cross-locale-shadowing",
        de == ("Weiterlesen".into(), "No posts yet".into()),
        format!(
            "selected {selected:?}: blog-read-more={:?} (blog de; the app's en override does not leak), \
             blog-empty={:?} (falls back to en per message)",
            de.0, de.1
        ),
    );
    let en_view = blog::LOADER.select_languages(&[langid!("en")]);
    check(
        "4b.per-request-language-needs-a-view",
        en_view.get("blog-read-more") == "Continue reading" && blog::read_more() == "Weiterlesen",
        "the loader has one current language list; select_languages() returns a second loader sharing the bundles \
         (Arc clone + Vec per call)",
    );

    let selected_gb = select(&[langid!("en-GB")]);
    blog::LOADER.set_use_isolating(false);
    let gb = (blog::read_more(), blog::comments(3));
    check(
        "4b.fallback.en-GB",
        gb == ("Carry on reading".into(), "3 comments".into()),
        format!("blog-read-more={:?} (app en-GB), blog-comments(3)={:?} (blog en)", gb.0, gb.1),
    );
    // available_languages() lists a locale once per asset source and does not
    // deduplicate, so Filtering negotiation returns `en` twice and
    // load_languages() parses and bundles the `en` files twice.
    let bundles = Cell::new(0);
    blog::LOADER.with_bundles_mut(|_| bundles.set(bundles.get() + 1));
    result(
        "4b.multiplexor-duplicates-locales",
        format!(
            "select(en) -> {selected_en:?}; select(en-GB) -> {selected_gb:?}; {} bundles loaded for en-GB \
             where 3 files exist (app en-GB, app en, blog en); Filtering also puts en-GB behind en for an en request",
            bundles.get()
        ),
    );

    let missing = blog::LOADER.get("blog-nope");
    result("4b.missing-id", format!("runtime get(\"blog-nope\") -> {missing:?} (fl! would reject it at compile time)"));

    result(
        "4b.model",
        "per-key override across crates by reloading the feature's own loader with an AssetsMultiplexor that \
         lists the app's files first: the feature's fl! calls see it, locales fall back per message without \
         shadowing, but each file is a separate bundle (no term/reference sharing across layers); the app \
         must know the feature's domain, loader static and assets type; fl! checks ids and argument names \
         against the feature's fallback-language file at compile time, but cargo does not know fl! read the \
         file, so the check goes stale (probe -- fail); files read at runtime in debug, embedded in release \
         (a new file needs a recompile there: probe -- rebuild); an FTL syntax error is logged and the entry \
         dropped; lookup returns String",
    );

    let failures = FAILURES.with(Cell::get);
    println!("SUMMARY: {failures} failure(s)");
    if failures > 0 {
        std::process::exit(1);
    }
}
