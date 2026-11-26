//! Check 5: rough runtime cost per library, measured in one release process.
//!
//! `cargo +stable run --release -p cost`
//!
//! * Startup: the first use of each library (parse, build bundles), timed
//!   once before anything else touches that library.
//! * Steady state: 100_000 formats per case, best of 5 runs, plus allocation
//!   calls per format from a counting global allocator (`alloc_count`).
//! * Which of the loader types can be shared across threads.
//!
//! Cases format the blog's `blog-comments` (`$count` = 3, a plural select),
//! `blog-read-more` (plain text) in `en`, or `blog-empty` in `de`, which falls
//! back to `en`. Each library is driven the way its users call it: fluent-bundle
//! through `catalogue::Stack` bundles and `Chain`, fluent-templates through the
//! blog's `static_loader!` (plus `lookup_single_language`, which skips the
//! language negotiation `lookup` repeats on every call), i18n-embed through the
//! blog's `fl!` functions, rust-i18n through the blog's `t!` functions. Outputs
//! are checked first. Binary sizes come from `cargo +stable run -p probe -- size`.
#![deny(unsafe_code)]

mod alloc_count;

use std::borrow::Cow;
use std::cell::Cell;
use std::collections::HashMap;
use std::fmt::Display;
use std::hint::black_box;
use std::marker::PhantomData;
use std::time::Instant;

use alloc_count::allocations;
use catalogue::{Chain, Stack};
use fluent_bundle::{FluentArgs, FluentResource};
use fluent_templates::fluent_bundle::FluentValue;
use fluent_templates::{Loader, MultiLoader, static_loader};
use unic_langid::LanguageIdentifier;

#[global_allocator]
static GLOBAL: alloc_count::Counting = alloc_count::Counting;

const N: u32 = 100_000;
const RUNS: usize = 5;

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
    // The theme's files as a second fluent-templates loader, to time a
    // MultiLoader lookup that the first loader cannot answer.
    static THEME = {
        locales: "../feature-theme/locales",
        fallback_language: "en",
        customise: |bundle| bundle.set_use_isolating(false),
    };
}

/// Formats `id`'s value; returns the length so the result is used.
fn format_len(bundle: &fluent_bundle::FluentBundle<&FluentResource>, id: &str, args: Option<&FluentArgs<'_>>) -> usize {
    let pattern = bundle.get_message(id).and_then(|m| m.value()).expect("message");
    bundle.format_pattern(pattern, args, &mut Vec::new()).len()
}

/// Runs `f` once: (value, microseconds, allocation calls).
fn once<T>(f: impl FnOnce() -> T) -> (T, f64, u64) {
    let a0 = allocations();
    let t0 = Instant::now();
    let value = f();
    let us = t0.elapsed().as_nanos() as f64 / 1e3;
    (value, us, allocations() - a0)
}

fn startup(id: &str, us: f64, allocs: u64, what: &str) {
    result(&format!("5.startup.{id}"), format!("{us:.0} µs, {allocs} allocs ({what})"));
}

/// Best of `RUNS` runs of `N` calls: (ns per call, ms per N calls, allocs per call).
fn bench<T>(id: &str, mut f: impl FnMut() -> T) {
    for _ in 0..1_000 {
        black_box(f());
    }
    let mut best = f64::MAX;
    let mut allocs = 0;
    for _ in 0..RUNS {
        let a0 = allocations();
        let t0 = Instant::now();
        for _ in 0..N {
            black_box(f());
        }
        best = best.min(t0.elapsed().as_nanos() as f64);
        allocs = allocations() - a0;
    }
    result(
        &format!("5.time.{id}"),
        format!(
            "{:.1} ms per 100k ({:.0} ns/op), {:.2} allocs/op",
            best / 1e6,
            best / f64::from(N),
            allocs as f64 / f64::from(N)
        ),
    );
}

/// Compile-time trait queries (the `impls` crate's trick): an inherent const
/// that exists only when the bound holds wins over the blanket trait's const,
/// so `SendProbe::<T>::YES` compiles for every `T` and says whether `T: Send`.
struct SendProbe<T: ?Sized>(PhantomData<T>);
struct SyncProbe<T: ?Sized>(PhantomData<T>);
trait NotSend {
    const YES: bool = false;
}
trait NotSync {
    const YES: bool = false;
}
impl<T: ?Sized> NotSend for SendProbe<T> {}
impl<T: ?Sized> NotSync for SyncProbe<T> {}
impl<T: ?Sized + Send> SendProbe<T> {
    const YES: bool = true;
}
impl<T: ?Sized + Sync> SyncProbe<T> {
    const YES: bool = true;
}

macro_rules! threads {
    ($name:literal, $t:ty) => {
        result(
            concat!("5.threads.", $name),
            format!("Send={} Sync={}", SendProbe::<$t>::YES, SyncProbe::<$t>::YES),
        )
    };
}

fn main() {
    let en: LanguageIdentifier = "en".parse().expect("valid");
    let de: LanguageIdentifier = "de".parse().expect("valid");

    // ---- startup: first use of each library ----
    let (stack, parse_us, parse_allocs) = once(|| Stack::new().base(feature_blog::catalogue()).expect("parses"));
    startup("fluent-bundle.parse", parse_us, parse_allocs, "Stack: parse blog en+de");
    let ((b_en, b_de), build_us, build_allocs) = once(|| (stack.bundle(&en), stack.bundle(&de)));
    startup("fluent-bundle.bundles", build_us, build_allocs, "Stack: build en and de bundles");
    let (_, ft_us, ft_allocs) = once(|| fluent_templates_blog::read_more(&en));
    startup("fluent-templates", ft_us, ft_allocs, "first lookup: LazyLock parses en+de, builds bundles and fallbacks");
    let (_, ie_us, ie_allocs) = once(i18n_embed_blog::read_more);
    startup("i18n-embed", ie_us, ie_allocs, "first fl!: LazyLock creates the loader and loads en");
    let (_, ri_us, ri_allocs) = once(|| rust_i18n_blog::read_more("en"));
    startup("rust-i18n", ri_us, ri_allocs, "first t!: LazyLock builds the generated tables");

    // ---- outputs, checked before timing ----
    let mut count3 = FluentArgs::new();
    count3.set("count", 3);
    let format = |bundle: &fluent_bundle::FluentBundle<&FluentResource>, id: &str, args: Option<&FluentArgs<'_>>| {
        let pattern = bundle.get_message(id).and_then(|m| m.value()).expect("message");
        bundle.format_pattern(pattern, args, &mut Vec::new()).into_owned()
    };
    let chain_de = Chain::new([&b_de.bundle, &b_en.bundle]);
    let ft_args = HashMap::from([(Cow::Borrowed("count"), FluentValue::from(3))]);
    let outputs = [
        (
            "fluent-bundle",
            format(&b_en.bundle, "blog-comments", Some(&count3)),
            format(&b_en.bundle, "blog-read-more", None),
            chain_de.format("blog-empty", None).map(|f| f.value.into_owned()).unwrap_or_default(),
        ),
        (
            "fluent-templates",
            fluent_templates_blog::LOCALES.lookup_with_args(&en, "blog-comments", &ft_args),
            fluent_templates_blog::LOCALES.lookup(&en, "blog-read-more"),
            fluent_templates_blog::LOCALES.lookup(&de, "blog-empty"),
        ),
        (
            "i18n-embed",
            i18n_embed_blog::comments(3),
            i18n_embed_blog::read_more(),
            String::new(),
        ),
        (
            "rust-i18n",
            rust_i18n_blog::comments("en", 3).into_owned(),
            rust_i18n_blog::read_more("en").into_owned(),
            rust_i18n_blog::empty("de").into_owned(),
        ),
    ];
    for (lib, plural, plain, fallback) in &outputs {
        // i18n-embed formats in the loader's current language; its de
        // fallback is checked after `select(de)` below.
        let (fallback_ok, fallback_text) = if *lib == "i18n-embed" {
            (true, "checked after select(de) below".to_owned())
        } else {
            (fallback == "No posts yet", format!("{fallback:?}"))
        };
        check(
            &format!("5.outputs.{lib}"),
            plural == "3 comments" && plain == "Read more" && fallback_ok,
            format!("{plural:?}, {plain:?}, de fallback {fallback_text}"),
        );
    }

    // ---- steady state ----
    bench("fluent-bundle.plural.args-prebuilt", || format_len(&b_en.bundle, "blog-comments", Some(&count3)));
    bench("fluent-bundle.plural.args-per-call", || {
        let mut args = FluentArgs::new();
        args.set("count", black_box(3));
        format_len(&b_en.bundle, "blog-comments", Some(&args))
    });
    let mut out = String::with_capacity(64);
    bench("fluent-bundle.plural.write-into-reused-string", || {
        out.clear();
        let b = &b_en.bundle;
        let pattern = b.get_message("blog-comments").and_then(|m| m.value()).expect("message");
        b.write_pattern(&mut out, pattern, Some(&count3), &mut Vec::new()).expect("fmt");
        out.len()
    });
    bench("fluent-bundle.plain", || format_len(&b_en.bundle, "blog-read-more", None));
    bench("fluent-bundle.fallback-de-to-en", || {
        chain_de.format("blog-empty", None).map(|f| f.value.len())
    });
    let layered = Stack::new()
        .base(feature_blog::catalogue())
        .and_then(|s| s.over(feature_theme::catalogue()))
        .expect("parses");
    let l_en = layered.bundle(&en);
    bench("fluent-bundle.plural.blog+theme-layers", || format_len(&l_en.bundle, "blog-comments", Some(&count3)));
    let blog_en = FluentResource::try_new(feature_blog::CATALOGUE.files[0].source.to_owned()).expect("parses");
    let mut concurrent = fluent_bundle::concurrent::FluentBundle::new_concurrent(vec![en.clone()]);
    concurrent.set_use_isolating(false);
    concurrent.add_resource(&blog_en).expect("no duplicates");
    bench("fluent-bundle.concurrent.plural.args-prebuilt", || {
        let pattern = concurrent.get_message("blog-comments").and_then(|m| m.value()).expect("message");
        concurrent.format_pattern(pattern, Some(&count3), &mut Vec::new()).len()
    });

    let ft = &*fluent_templates_blog::LOCALES;
    bench("fluent-templates.plural", || ft.lookup_with_args(&en, "blog-comments", &ft_args).len());
    bench("fluent-templates.plain", || ft.lookup(&en, "blog-read-more").len());
    // The same lookup without the language negotiation `lookup` runs on every
    // call (StaticLoader::lookup_complete collects the bundle keys into a Vec
    // and calls negotiate_languages each time).
    bench("fluent-templates.plain.single-language", || {
        ft.lookup_single_language(&en, "blog-read-more", None::<&HashMap<&str, FluentValue>>)
            .map(|s| s.len())
    });
    bench("fluent-templates.fallback-de-to-en", || ft.lookup(&de, "blog-empty").len());
    let multi: MultiLoader = MultiLoader::from_iter([
        Box::new(&*THEME) as Box<dyn Loader + Send + Sync>,
        Box::new(&*fluent_templates_blog::LOCALES),
    ]);
    check(
        "5.outputs.fluent-templates.multiloader",
        multi.lookup_with_args(&en, "blog-comments", &ft_args) == "3 comments",
        "MultiLoader[theme, blog] answers blog-comments from the second loader",
    );
    bench("fluent-templates.plural.multiloader-second", || {
        multi.lookup_with_args(&en, "blog-comments", &ft_args).len()
    });

    bench("i18n-embed.plural", || i18n_embed_blog::comments(black_box(3)).len());
    bench("i18n-embed.plain", || i18n_embed_blog::read_more().len());
    let (selected, select_us, select_allocs) = once(|| {
        i18n_embed::select(&*i18n_embed_blog::LOADER, &i18n_embed_blog::Localizations, std::slice::from_ref(&de))
            .expect("select")
    });
    i18n_embed_blog::LOADER.set_use_isolating(false);
    startup("i18n-embed.select-de", select_us, select_allocs, "select(de): negotiate, reload de+en");
    let ie_fallback = i18n_embed_blog::LOADER.get("blog-empty");
    check(
        "5.outputs.i18n-embed.fallback",
        ie_fallback == "No posts yet" && selected.len() == 2,
        format!(
            "selected {:?}; de blog-empty {ie_fallback:?}",
            selected.iter().map(ToString::to_string).collect::<Vec<_>>()
        ),
    );
    bench("i18n-embed.fallback-de-to-en", || i18n_embed_blog::LOADER.get("blog-empty").len());

    bench("rust-i18n.plural", || rust_i18n_blog::comments("en", black_box(3)).len());
    bench("rust-i18n.plain", || rust_i18n_blog::read_more("en").len());
    bench("rust-i18n.fallback-de-to-en", || rust_i18n_blog::empty("de").len());

    // ---- sharing across threads ----
    threads!("fluent_bundle::FluentBundle", fluent_bundle::FluentBundle<&'static FluentResource>);
    threads!(
        "fluent_bundle::concurrent::FluentBundle",
        fluent_bundle::concurrent::FluentBundle<&'static FluentResource>
    );
    threads!("fluent_templates::StaticLoader", fluent_templates::StaticLoader);
    threads!("i18n_embed::fluent::FluentLanguageLoader", i18n_embed::fluent::FluentLanguageLoader);
    threads!("catalogue::Stack", catalogue::Stack);

    let failures = FAILURES.with(Cell::get);
    println!("SUMMARY: {failures} failure(s)");
    if failures > 0 {
        std::process::exit(1);
    }
}
