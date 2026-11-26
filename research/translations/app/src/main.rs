//! Research build: per-key override and extension of Fluent translation
//! catalogues across feature crates, in the style of Symfony bundle
//! translations (bundles ship catalogues, later resources replace earlier ones
//! per message id, the app's `translations/` wins, locales fall back per
//! message).
//!
//! Crates (edition 2024, no hand-written `unsafe` outside `cost`'s allocation
//! counter):
//!
//! * `catalogue`: `Catalogue` (a feature's `.ftl` sources per locale), the
//!   `linkme` registry `CATALOGUES`, `Stack` (explicit precedence list, one
//!   `FluentBundle` per locale, `add_resource` for base layers and
//!   `add_resource_overriding` above them, with a provenance `Report`),
//!   `Chain` (per-message locale fallback) and `negotiate` (fluent-langneg).
//! * `feature-blog`: `en` and `de` messages (`de` lacks `blog-empty`).
//! * `feature-theme`: overrides the blog's `-brand` term and
//!   `blog-read-more`, adds `theme-color` and `theme-toggle`. No dependency on
//!   the blog crate.
//! * `app` (this crate): overrides `blog-empty`, adds `app-welcome` (which
//!   references a blog message that references the theme's term) and an
//!   `en-GB` file with only `theme-color`. Runs checks 1-3.
//! * `compare/*`: the same blog/app split built on fluent-templates,
//!   i18n-embed and rust-i18n (check 4), each with its own app binary;
//!   `compare/i18n-embed/fl-control` and `fl-typo` are the i18n-embed-fl
//!   must-not-compile pair (`fl-typo` is not a default member);
//!   `compare/rust-i18n/blog-tracked` reads rust-i18n-blog's YAML from a crate
//!   whose build script registers the locale directory with cargo.
//! * `cost`: release-mode timing and allocation counts per library, plus one
//!   small binary per library, one through `catalogue::Stack` and a std-only
//!   baseline for size (check 5).
//! * `subject`: prints what each library's blog crate sees at runtime (`en`
//!   text, `fr` text, locale list), for `probe`.
//! * `probe`: drives nested cargo builds: the must-not-compile pair, where
//!   locale syntax errors surface, whether a locale edit or a new locale file
//!   is picked up by `cargo build`, and binary sizes. It edits locale files in
//!   place and restores them (backups in `target/probe-backup`).
//!
//! What the PASS/RESULT lines of this binary establish:
//!
//! 1. fluent-bundle 0.16.0 (`add_resource` at src/bundle.rs:192,
//!    `add_resource_overriding` at :297) merges layers per message id: theme
//!    and app overrides win, untouched ids come from the layer that defined
//!    them, and a term override changes every message that references the
//!    term, because references resolve at format time against the whole
//!    bundle. Overrides replace whole messages (attributes included). On a
//!    duplicate id `add_resource` keeps the first definition, still adds the
//!    rest of the resource and returns `Err(Vec<FluentError::Overriding>)`;
//!    adding layers top-down with `add_resource` gives the same bundle as
//!    bottom-up `add_resource_overriding` and lists the shadowed ids.
//!    Messages, terms and functions share one slot per bare name, so
//!    `add_resource_overriding` can replace a message with a term or a
//!    builtin function with a message.
//! 2. fluent-langneg orders locales (`en-GB` -> `en-GB, en`; `de-AT` -> `de`;
//!    siblings such as `en-US` are included by `Filtering`); a `FluentBundle`
//!    has no fallback; per-message fallback across per-locale bundles is about
//!    fifteen lines (`Chain`) or fluent-fallback's `Localization`, which needs
//!    a generator with an async `Stream` type and is `!Send`. References inside
//!    a message never fall back across bundles; flattening fallback locales
//!    into one bundle fixes that but formats fallback messages with the
//!    requested locale's plural rules. Whether a lower layer's `en-GB` beats a
//!    higher layer's `en` is a merge-order decision, shown both ways.
//! 3. Catalogues embedded with `include_str!` register through the linkme
//!    slice or explicit functions; both give identical bundles because
//!    precedence comes from the app's layer list; the slice order is printed
//!    and not used. Syntax errors surface only at runtime as `Junk` entries;
//!    CRLF checkouts parse to the same messages.
//!
//! The other binaries establish:
//!
//! 4. Per library (fluent-templates 0.15.1, i18n-embed 0.16.0 with
//!    i18n-embed-fl 0.10.1, rust-i18n 4.2.4): how an app overrides a
//!    dependency's messages (MultiLoader in front or re-embedding the files;
//!    reloading the feature's own loader with the app's assets first;
//!    `rust_i18n::extend!`, one extender per dependency), whether a term
//!    override reaches the dependency's messages (only inside one merged
//!    bundle: this build's `Stack`, or fluent-templates with the dependency's
//!    files re-embedded), how locales fall back, and what happens at compile
//!    time: only fl! validates ids and argument names, and that validation, like
//!    rust-i18n's YAML parsing and every directory listing, is invisible to
//!    cargo, so a later locale change can leave a binary stale; a build script
//!    printing `cargo::rerun-if-changed=<locale dir>` fixes both edits and new
//!    files (shown for rust-i18n).
//! 5. Time per format and allocations per format for 100k formats, first-use
//!    cost, thread-safety of the loader types, and release / fat-LTO binary
//!    size over a std-only baseline, with each release binary's code
//!    attributed to crates through an MSVC link map.
//!
//! Commands (from this directory; every binary prints PASS/FAIL/RESULT lines
//! and ends with `SUMMARY`):
//!
//! ```text
//! cargo +stable run -p app                           checks 1-3
//! cargo +stable run -p app --release                 checks 1-3, release link order of the slice
//! cargo +stable run -p fluent-templates-app          check 4: fluent-templates
//! cargo +stable run -p i18n-embed-app                check 4: i18n-embed (rust-embed reads files at runtime in dev)
//! cargo +stable run -p i18n-embed-app --release      check 4: i18n-embed with files embedded
//! cargo +stable run -p rust-i18n-app                 check 4: rust-i18n
//! cargo +stable run -p probe -- fail                 check 4: compile-time validation (must-not-compile pair), syntax errors
//! cargo +stable run -p probe -- rebuild              check 4: is a locale edit / new locale file picked up, per library
//! cargo +stable run --release -p cost                check 5: time and allocations per format, startup cost
//! cargo +stable run -p probe -- size                 check 5: release and fat-LTO binary size per library
//! cargo +stable run -p probe -- all                  the three probe modes in sequence
//! ```
#![forbid(unsafe_code)]

use std::borrow::Borrow;
use std::cell::Cell;
use std::fmt::Display;
use std::marker::PhantomData;
use std::pin::Pin;
use std::task::{Context, Poll};

use catalogue::{CATALOGUES, Catalogue, Chain, Ftl, Kind, Mode, Order, Stack};
use fluent_bundle::{FluentArgs, FluentBundle, FluentError, FluentResource};
use fluent_syntax::ast;
use linkme::distributed_slice;
use unic_langid::LanguageIdentifier;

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

/// The app's own catalogue: one override of a blog message, one new message,
/// and an `en-GB` file with only what differs from `en`.
static APP: Catalogue = Catalogue {
    feature: "app",
    files: &[
        Ftl {
            locale: "en",
            source: include_str!("../locales/en/app.ftl"),
        },
        Ftl {
            locale: "en-GB",
            source: include_str!("../locales/en-GB/app.ftl"),
        },
    ],
};

#[distributed_slice(CATALOGUES)]
static REGISTER: &Catalogue = &APP;

/// The app's precedence list, lowest first. Names are looked up in the
/// link-time registry or matched to the explicit functions (check 3).
const LAYERS: [(&str, Mode); 3] = [("blog", Mode::Base), ("theme", Mode::Over), ("app", Mode::Over)];

fn langid(s: &str) -> LanguageIdentifier {
    s.parse().expect("valid language identifier")
}

/// One argument set that satisfies every message in the catalogues; Fluent
/// ignores arguments a message does not use.
fn all_args() -> FluentArgs<'static> {
    let mut args = FluentArgs::new();
    args.set("count", 3);
    args.set("author", "Ana");
    args.set("mode", "dark");
    args
}

fn count(n: i64) -> FluentArgs<'static> {
    let mut args = FluentArgs::new();
    args.set("count", n);
    args
}

fn errors_text(errors: &[FluentError]) -> String {
    errors.iter().map(|e| e.to_string()).collect::<Vec<_>>().join("; ")
}

/// The formatted value of `id`, `<missing>`, or the value with its errors.
fn show<R: Borrow<FluentResource>>(
    bundle: &FluentBundle<R>,
    id: &str,
    args: Option<&FluentArgs<'_>>,
) -> String {
    let Some(pattern) = bundle.get_message(id).and_then(|m| m.value()) else {
        return "<missing>".into();
    };
    let mut errors = Vec::new();
    let value = bundle.format_pattern(pattern, args, &mut errors).into_owned();
    if errors.is_empty() {
        value
    } else {
        format!("{value} <errors: {}>", errors_text(&errors))
    }
}

fn show_chain<R: Borrow<FluentResource>>(chain: &Chain<'_, R>, id: &str, args: Option<&FluentArgs<'_>>) -> String {
    match chain.format(id, args) {
        None => "<missing>".into(),
        Some(f) if f.errors.is_empty() => format!("{} ({})", f.value, f.locale),
        Some(f) => format!("{} ({}) <errors: {}>", f.value, f.locale, errors_text(&f.errors)),
    }
}

fn parse(source: &str) -> FluentResource {
    FluentResource::try_new(source.to_owned()).expect("catalogue parses")
}

/// Message ids (not terms: terms cannot be formatted directly) of every file
/// of the given catalogues.
fn message_ids(catalogues: &[&Catalogue]) -> Vec<String> {
    let mut ids: Vec<String> = catalogues
        .iter()
        .flat_map(|c| c.files.iter())
        .flat_map(|f| {
            catalogue::ids(&parse(f.source))
                .filter(|(_, kind)| *kind == Kind::Message)
                .map(|(name, _)| name.to_owned())
                .collect::<Vec<_>>()
        })
        .collect();
    ids.sort();
    ids.dedup();
    ids
}

fn explicit_stack() -> Stack {
    Stack::new()
        .base(feature_blog::catalogue())
        .and_then(|s| s.over(feature_theme::catalogue()))
        .and_then(|s| s.over(&APP))
        .expect("catalogues parse")
}

// ---------------------------------------------------------------------------
// Check 1: per-key override with add_resource / add_resource_overriding.
// ---------------------------------------------------------------------------

static CLASH_LOWER: Catalogue = Catalogue {
    feature: "lower",
    files: &[Ftl {
        locale: "en",
        source: "brand = Brand message\nuses-brand = Our { brand }\n",
    }],
};

static CLASH_UPPER: Catalogue = Catalogue {
    feature: "upper",
    files: &[Ftl {
        locale: "en",
        source: "-brand = Brand term\n",
    }],
};

fn check1() {
    let en = langid("en");
    let de = langid("de");
    let stack = explicit_stack();
    let s_en = stack.bundle(&en);
    let s_de = stack.bundle(&de);
    let (b_en, b_de) = (&s_en.bundle, &s_de.bundle);

    result(
        "1.layers",
        format!("{:?} (lowest first); blog = add_resource, theme/app = add_resource_overriding", stack.features()),
    );

    let read_more = (show(b_en, "blog-read-more", None), show(b_de, "blog-read-more", None));
    check(
        "1.override.theme-over-blog",
        read_more == ("Continue reading".into(), "Weiterlesen …".into()),
        format!("blog-read-more en={:?} de={:?}", read_more.0, read_more.1),
    );
    let empty = show(b_en, "blog-empty", None);
    check(
        "1.override.app-over-blog",
        empty == "Nothing here yet. Write the first post!",
        format!("blog-empty en={empty:?}"),
    );

    let winners = &s_en.report.winners;
    let from = |id: &str| winners.get(id).map(|o| o.to_string()).unwrap_or_default();
    let lower = (
        show(b_en, "blog-comments", Some(&count(1))),
        show(b_en, "blog-comments", Some(&count(3))),
        show(b_de, "blog-comments", Some(&count(3))),
        show(b_en, "theme-toggle", Some(&all_args())),
    );
    check(
        "1.lower-layers",
        lower
            == (
                "One comment".into(),
                "3 comments".into(),
                "3 Kommentare".into(),
                "Switch to dark mode".into(),
            )
            && from("blog-comments") == "blog/en"
            && from("theme-toggle") == "theme/en",
        format!(
            "blog-comments(1)={:?} (3)={:?} de(3)={:?} from {}; theme-toggle={:?} from {}",
            lower.0,
            lower.1,
            lower.2,
            from("blog-comments"),
            lower.3,
            from("theme-toggle")
        ),
    );

    let title = (show(b_en, "blog-title", None), show(b_de, "blog-title", None));
    check(
        "1.term-override-reaches-lower-messages",
        title == ("Journal posts".into(), "Journal-Beiträge".into())
            && from("blog-title") == "blog/en"
            && from("-brand") == "theme/en",
        format!(
            "blog-title (defined by {}) en={:?} de={:?}; -brand answered by {}",
            from("blog-title"),
            title.0,
            title.1,
            from("-brand")
        ),
    );
    let welcome = show(b_en, "app-welcome", None);
    check(
        "1.reference-chain-across-layers",
        welcome == "Welcome! Browse the Journal posts.",
        format!("app-welcome (app -> blog-title (blog) -> -brand (theme)) = {welcome:?}"),
    );

    // An override replaces the whole message: the blog's `.title` attribute
    // is gone once the theme redefines `blog-read-more` without it.
    let blog_only = Stack::new().base(feature_blog::catalogue()).expect("parses");
    let blog_en = blog_only.bundle(&en);
    let attrs = |b: &FluentBundle<&FluentResource>| -> Vec<String> {
        b.get_message("blog-read-more")
            .map(|m| m.attributes().map(|a| a.id().to_owned()).collect())
            .unwrap_or_default()
    };
    check(
        "1.override-replaces-attributes",
        attrs(&blog_en.bundle) == ["title"] && attrs(b_en).is_empty(),
        format!(
            "blog-read-more attributes: blog alone {:?}, after theme override {:?}",
            attrs(&blog_en.bundle),
            attrs(b_en)
        ),
    );

    let overrides: Vec<String> = s_en
        .report
        .overrides
        .iter()
        .map(|(id, old, new)| format!("{id}: {old} -> {new}"))
        .collect();
    check(
        "1.report.overrides",
        overrides
            == [
                "-brand: blog/en -> theme/en",
                "blog-read-more: blog/en -> theme/en",
                "blog-empty: blog/en -> app/en",
            ],
        format!("{overrides:?} (the merge knows every replaced definition; add_resource_overriding itself returns ())"),
    );

    // add_resource on duplicate ids: put the theme next to the blog as a
    // second base layer instead of above it.
    let siblings = Stack::new()
        .base(feature_blog::catalogue())
        .and_then(|s| s.base(feature_theme::catalogue()))
        .expect("parses");
    let sib = siblings.bundle(&en);
    let collisions: Vec<String> = sib
        .report
        .collisions
        .iter()
        .map(|(origin, e)| format!("{origin}: {e:?}"))
        .collect();
    let kept = (
        show(&sib.bundle, "blog-read-more", None),
        show(&sib.bundle, "blog-title", None),
    );
    check(
        "1.add_resource.duplicate-keeps-first",
        kept == ("Read more".into(), "Blog posts".into()),
        format!("blog-read-more={:?} blog-title={:?} (theme's definitions dropped)", kept.0, kept.1),
    );
    check(
        "1.add_resource.duplicate-reports-overriding",
        collisions.len() == 2
            && collisions[0].contains("Overriding { kind: Term, id: \"brand\" }")
            && collisions[1].contains("Overriding { kind: Message, id: \"blog-read-more\" }"),
        format!("{collisions:?}"),
    );
    let partial = show(&sib.bundle, "theme-toggle", Some(&all_args()));
    check(
        "1.add_resource.err-is-partial",
        partial == "Switch to dark mode",
        format!(
            "after Err, the resource's other entries are in the bundle: theme-toggle={partial:?} \
             (and the resource itself is kept: bundle.rs pushes it before returning)"
        ),
    );

    // The same layering top-down with add_resource only: the first definition
    // of each id wins, so adding app, theme, blog in that order equals
    // bottom-up overriding, and the Overriding errors list the shadowed ids.
    let resources: Vec<(&str, FluentResource)> = [&APP, feature_theme::catalogue(), feature_blog::catalogue()]
        .iter()
        .flat_map(|c| c.files.iter().filter(|f| f.locale == "en").map(|f| (c.feature, parse(f.source))))
        .collect();
    let mut top_down = FluentBundle::new(vec![en.clone()]);
    top_down.set_use_isolating(false);
    let mut shadowed = Vec::new();
    for (feature, res) in &resources {
        if let Err(errors) = top_down.add_resource(res) {
            for e in errors {
                if let FluentError::Overriding { kind, id } = e {
                    shadowed.push(format!("{feature}:{kind:?}:{id}"));
                }
            }
        }
    }
    let ids = message_ids(&[feature_blog::catalogue(), feature_theme::catalogue(), &APP]);
    let args = all_args();
    let differing: Vec<&String> = ids
        .iter()
        .filter(|id| show(&top_down, id, Some(&args)) != show(b_en, id, Some(&args)))
        .collect();
    check(
        "1.top-down-add_resource-equals-overriding",
        differing.is_empty() && shadowed == ["blog:Term:brand", "blog:Message:blog-read-more", "blog:Message:blog-empty"],
        format!(
            "{} message ids compared, {} differ; shadowed (from Overriding errors) = {shadowed:?}",
            ids.len(),
            differing.len()
        ),
    );

    // One slot per bare name: a term `-brand` above a message `brand`.
    let clash = Stack::new()
        .base(&CLASH_LOWER)
        .and_then(|s| s.over(&CLASH_UPPER))
        .expect("parses");
    let c = clash.bundle(&en);
    let clash_as_base = Stack::new()
        .base(&CLASH_LOWER)
        .and_then(|s| s.base(&CLASH_UPPER))
        .expect("parses");
    let cb = clash_as_base.bundle(&en);
    check(
        "1.message-term-share-a-slot",
        c.bundle.get_message("brand").is_none()
            && show(&c.bundle, "uses-brand", None).starts_with("Our {brand} <errors:")
            && c.report.kind_clashes.len() == 1
            && show(&cb.bundle, "uses-brand", None) == "Our Brand message"
            && cb.report.collisions.len() == 1,
        format!(
            "term -brand over message brand: get_message(\"brand\")={:?}, uses-brand={:?}; \
             as base siblings: uses-brand={:?}, collision {:?}",
            c.bundle.get_message("brand").map(|_| "Some"),
            show(&c.bundle, "uses-brand", None),
            show(&cb.bundle, "uses-brand", None),
            cb.report.collisions.iter().map(|(_, e)| format!("{e:?}")).collect::<Vec<_>>()
        ),
    );

    // Functions live in the same map: a message named NUMBER replaces the
    // builtin under add_resource_overriding, and is refused by add_resource.
    let number_res = parse("NUMBER = shadowed\nn = { NUMBER($x) }\n");
    let mut with_override = FluentBundle::new(vec![en.clone()]);
    with_override.set_use_isolating(false);
    with_override.add_builtins().expect("builtins");
    with_override.add_resource_overriding(&number_res);
    let mut with_add = FluentBundle::new(vec![en.clone()]);
    with_add.set_use_isolating(false);
    with_add.add_builtins().expect("builtins");
    let add_err = with_add.add_resource(&number_res).err().map(|e| format!("{e:?}"));
    let mut x = FluentArgs::new();
    x.set("x", 5);
    result(
        "1.message-replaces-builtin-function",
        format!(
            "add_resource_overriding: n={:?}; add_resource: {add_err:?}, n={:?}",
            show(&with_override, "n", Some(&x)),
            show(&with_add, "n", Some(&x))
        ),
    );
}

// ---------------------------------------------------------------------------
// Check 2: locale fallback.
// ---------------------------------------------------------------------------

static SPECIFIC_LOWER: Catalogue = Catalogue {
    feature: "lower",
    files: &[
        Ftl {
            locale: "en",
            source: "k = Lower en\n",
        },
        Ftl {
            locale: "en-GB",
            source: "k = Lower en-GB\n",
        },
    ],
};

static SPECIFIC_UPPER: Catalogue = Catalogue {
    feature: "upper",
    files: &[Ftl {
        locale: "en",
        source: "k = Upper en\n",
    }],
};

/// A German message referencing a message that only exists in English.
static HINT: Catalogue = Catalogue {
    feature: "hint",
    files: &[Ftl {
        locale: "de",
        source: "blog-hint = Tipp: { blog-empty }\n",
    }],
};

/// fluent-fallback asks a generator for one bundle per locale, lazily, and
/// falls back per message. The trait also requires an async `Stream` type;
/// this generator is used in sync mode only, so its stream is always empty.
struct StackGenerator<'s> {
    stack: &'s Stack,
}

struct NoStream<R>(PhantomData<R>);

impl<R> futures_core::Stream for NoStream<R> {
    type Item = fluent_fallback::generator::FluentBundleResult<R>;
    fn poll_next(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        Poll::Ready(None)
    }
}

impl<'s> fluent_fallback::generator::BundleGenerator for StackGenerator<'s> {
    type Resource = &'s FluentResource;
    type LocalesIter = std::vec::IntoIter<LanguageIdentifier>;
    type Iter = std::vec::IntoIter<fluent_fallback::generator::FluentBundleResult<&'s FluentResource>>;
    type Stream = NoStream<&'s FluentResource>;

    fn bundles_iter(
        &self,
        locales: Self::LocalesIter,
        _res_ids: rustc_hash::FxHashSet<fluent_fallback::types::ResourceId>,
    ) -> Self::Iter {
        locales
            .map(|l| Ok(self.stack.bundle(&l).bundle))
            .collect::<Vec<_>>()
            .into_iter()
    }
}

/// Compile-time trait query (the `impls` crate's trick): the inherent const
/// exists only when `T: Send`, and inherent items win over the blanket trait's
/// const, so the expression compiles either way and says whether `T: Send`.
struct SendProbe<T: ?Sized>(PhantomData<T>);
trait NotSend {
    const SEND: bool = false;
}
impl<T: ?Sized> NotSend for SendProbe<T> {}
impl<T: ?Sized + Send> SendProbe<T> {
    const SEND: bool = true;
}

fn check2() {
    let stack = explicit_stack();
    let available: Vec<LanguageIdentifier> = stack.locales().into_iter().collect();
    let en = langid("en");
    let names = |v: &[&LanguageIdentifier]| v.iter().map(|l| l.to_string()).collect::<Vec<_>>().join(", ");

    let cases = [("en-GB", "en-GB, en"), ("de-AT", "de, en"), ("de", "de, en"), ("fr", "en")];
    let mut ok = true;
    let mut seen = Vec::new();
    for (req, want) in cases {
        let got = names(&catalogue::negotiate(&[langid(req)], &available, &en));
        ok &= got == want;
        seen.push(format!("{req} -> [{got}]"));
    }
    check(
        "2.negotiate",
        ok,
        format!("available {:?}, default en, Filtering: {}", names(&available.iter().collect::<Vec<_>>()), seen.join("; ")),
    );
    let with_us: Vec<LanguageIdentifier> = ["en", "en-GB", "en-US", "de"].map(langid).to_vec();
    result(
        "2.negotiate.siblings",
        format!(
            "available [en, en-GB, en-US, de]: en-GB -> [{}] (Filtering also returns sibling regions; \
             Symfony's chain for en_GB is en_001, en)",
            names(&catalogue::negotiate(&[langid("en-GB")], &with_us, &en))
        ),
    );

    let bundles: Vec<(LanguageIdentifier, catalogue::Built<'_>)> =
        available.iter().map(|l| (l.clone(), stack.bundle(l))).collect();
    let bundle = |l: &str| &bundles.iter().find(|(id, _)| *id == langid(l)).expect("locale").1.bundle;
    check(
        "2.bundle-has-no-fallback",
        bundle("de").get_message("blog-empty").is_none() && bundle("en-GB").get_message("blog-read-more").is_none(),
        format!(
            "de bundle blog-empty={}; en-GB bundle blog-read-more={} (get_message only sees its own bundle)",
            show(bundle("de"), "blog-empty", None),
            show(bundle("en-GB"), "blog-read-more", None)
        ),
    );

    let chain_for = |req: &str| {
        let order = catalogue::negotiate(&[langid(req)], &available, &en);
        Chain::new(order.into_iter().map(|l| bundle(&l.to_string())))
    };
    let gb = chain_for("en-GB");
    let gb_vals = (
        show_chain(&gb, "theme-color", None),
        show_chain(&gb, "blog-read-more", None),
        show_chain(&gb, "blog-empty", None),
        show_chain(&gb, "app-welcome", None),
    );
    check(
        "2.chain.en-GB",
        gb_vals
            == (
                "Colour scheme (en-GB)".into(),
                "Continue reading (en)".into(),
                "Nothing here yet. Write the first post! (en)".into(),
                "Welcome! Browse the Journal posts. (en)".into(),
            ),
        format!("{gb_vals:?}"),
    );
    let de = chain_for("de");
    let de_vals = (show_chain(&de, "blog-empty", None), show_chain(&de, "blog-read-more", None));
    check(
        "2.chain.de-missing-key",
        de_vals == ("Nothing here yet. Write the first post! (en)".into(), "Weiterlesen … (de)".into()),
        format!("{de_vals:?} (the en answer is the app's en override: layers merge per locale first)"),
    );

    // Flattening the fallback locales into one bundle gives the same answers
    // for these catalogues.
    let gb_chain_locales = [langid("en-GB"), langid("en")];
    let flat = stack.flattened(&gb_chain_locales, Order::LocaleMajor);
    let ids = message_ids(&[feature_blog::catalogue(), feature_theme::catalogue(), &APP]);
    let args = all_args();
    let differing: Vec<&String> = ids
        .iter()
        .filter(|id| {
            let chained = gb.format(id, Some(&args)).map(|f| f.value.into_owned());
            let flattened = flat.bundle.get_message(id).and_then(|m| m.value()).map(|p| {
                flat.bundle.format_pattern(p, Some(&args), &mut Vec::new()).into_owned()
            });
            chained != flattened
        })
        .collect();
    check(
        "2.flattened-equals-chain",
        differing.is_empty(),
        format!("en-GB: {} ids, {} differ between Chain [en-GB, en] and one flattened bundle", ids.len(), differing.len()),
    );

    // References inside a message resolve in the bundle that answered it.
    let hinted = Stack::new()
        .base(feature_blog::catalogue())
        .and_then(|s| s.over(feature_theme::catalogue()))
        .and_then(|s| s.over(&APP))
        .and_then(|s| s.over(&HINT))
        .expect("parses");
    let h_de = hinted.bundle(&langid("de"));
    let h_en = hinted.bundle(&en);
    let h_chain = Chain::new([&h_de.bundle, &h_en.bundle]);
    let h_flat = hinted.flattened(&[langid("de"), en.clone()], Order::LocaleMajor);
    let hint = (show_chain(&h_chain, "blog-hint", None), show(&h_flat.bundle, "blog-hint", None));
    check(
        "2.references-do-not-fall-back",
        hint.0.starts_with("Tipp: {blog-empty} (de) <errors:") && hint.1 == "Tipp: Nothing here yet. Write the first post!",
        format!("de message referencing an en-only message: chain {:?}; flattened {:?}", hint.0, hint.1),
    );

    // Flattened fallback formats fallback messages with the requested
    // locale's plural rules: Japanese has only the `other` category.
    let ja_flat = stack.flattened(&[langid("ja"), en.clone()], Order::LocaleMajor);
    let ja_chain = Chain::new([bundle("en")]);
    let plural = (show_chain(&ja_chain, "blog-comments", Some(&count(1))), show(&ja_flat.bundle, "blog-comments", Some(&count(1))));
    check(
        "2.flattened-uses-requested-plural-rules",
        plural == ("One comment (en)".into(), "1 comments".into()),
        format!("ja falling back to en, count=1: chain {:?}; flattened ja bundle {:?}", plural.0, plural.1),
    );

    // Lower layer ships en-GB, higher layer overrides en: which wins for en-GB?
    let spec = Stack::new()
        .base(&SPECIFIC_LOWER)
        .and_then(|s| s.over(&SPECIFIC_UPPER))
        .expect("parses");
    let s_gb = spec.bundle(&langid("en-GB"));
    let s_en = spec.bundle(&en);
    let order = (
        show_chain(&Chain::new([&s_gb.bundle, &s_en.bundle]), "k", None),
        show(&spec.flattened(&gb_chain_locales, Order::LocaleMajor).bundle, "k", None),
        show(&spec.flattened(&gb_chain_locales, Order::LayerMajor).bundle, "k", None),
    );
    check(
        "2.specific-locale-vs-higher-layer",
        order == ("Lower en-GB (en-GB)".into(), "Lower en-GB".into(), "Upper en".into()),
        format!(
            "lower ships en+en-GB, upper overrides en; en-GB request: chain {:?}, flattened locale-major {:?}, \
             flattened layer-major {:?}",
            order.0, order.1, order.2
        ),
    );

    // fluent-fallback's Localization over the same per-locale bundles.
    let generator = StackGenerator { stack: &stack };
    let provider: Vec<LanguageIdentifier> = vec![langid("de"), en.clone()];
    let loc = fluent_fallback::Localization::with_env(Vec::<fluent_fallback::types::ResourceId>::new(), true, provider, generator);
    let mut errors = Vec::new();
    let value = loc
        .bundles()
        .format_value_sync("blog-empty", None, &mut errors)
        .ok()
        .flatten()
        .map(|v| v.into_owned());
    let errors: Vec<String> = errors.iter().map(|e| e.to_string()).collect();
    check(
        "2.fluent-fallback",
        value.as_deref() == Some("Nothing here yet. Write the first post!") && errors.len() == 1,
        format!("Localization [de, en] blog-empty={value:?}, errors={errors:?}"),
    );
    type Loc<'s> = fluent_fallback::Localization<StackGenerator<'s>, Vec<LanguageIdentifier>>;
    result(
        "2.fluent-fallback.cost",
        format!(
            "Localization: Send={}; needs BundleGenerator with an async Stream type (futures), \
             async-trait, Rc-cached non-concurrent bundles; FluentBundle (RefCell memoizer): Send={}; \
             probe control, concurrent::FluentBundle (Mutex memoizer): Send={}",
            SendProbe::<Loc<'static>>::SEND,
            SendProbe::<FluentBundle<&'static FluentResource>>::SEND,
            SendProbe::<fluent_bundle::concurrent::FluentBundle<&'static FluentResource>>::SEND,
        ),
    );

    // fluent-langneg 0.14 answers the same, in icu_locid types.
    let icu = |s: &str| s.parse::<fluent_langneg_icu::LanguageIdentifier>().expect("valid");
    let icu_available: Vec<_> = available.iter().map(|l| icu(&l.to_string())).collect();
    let icu_default = icu("en");
    let icu_seen: Vec<String> = cases
        .iter()
        .map(|(req, _)| {
            let got = fluent_langneg_icu::negotiate_languages(
                &[icu(req)],
                &icu_available,
                Some(&icu_default),
                fluent_langneg_icu::NegotiationStrategy::Filtering,
            );
            format!("{req} -> [{}]", got.iter().map(|l| l.to_string()).collect::<Vec<_>>().join(", "))
        })
        .collect();
    check(
        "2.fluent-langneg-0.14",
        icu_seen == seen,
        format!(
            "same results ({}); identifier type {} vs fluent-bundle's {}, so 0.14 needs a string round trip",
            icu_seen.join("; "),
            std::any::type_name::<fluent_langneg_icu::LanguageIdentifier>(),
            std::any::type_name::<LanguageIdentifier>()
        ),
    );
}

// ---------------------------------------------------------------------------
// Check 3: cross-crate embedding and registration.
// ---------------------------------------------------------------------------

fn stack_from(lookup: impl Fn(&str) -> Option<&'static Catalogue>) -> Result<Stack, String> {
    let mut stack = Stack::new();
    for (name, mode) in LAYERS {
        let c = lookup(name).ok_or_else(|| format!("layer {name:?} is not linked"))?;
        stack = stack.push(c, mode).map_err(|e| e.to_string())?;
    }
    Ok(stack)
}

/// Every message id formatted in every locale's chain (requested locale, then
/// `en`), as one comparable list.
fn snapshot(stack: &Stack) -> Vec<String> {
    let en = langid("en");
    let ids = message_ids(&[feature_blog::catalogue(), feature_theme::catalogue(), &APP]);
    let args = all_args();
    let built: Vec<(LanguageIdentifier, catalogue::Built<'_>)> =
        stack.locales().into_iter().map(|l| (l.clone(), stack.bundle(&l))).collect();
    let en_bundle = &built.iter().find(|(l, _)| *l == en).expect("en").1.bundle;
    let mut out = Vec::new();
    for (locale, b) in &built {
        let chain = Chain::new([&b.bundle, en_bundle]);
        for id in &ids {
            out.push(format!("{locale}:{id}={}", show_chain(&chain, id, Some(&args))));
        }
    }
    out
}

fn check3() {
    let linked: Vec<&str> = CATALOGUES.iter().map(|c| c.feature).collect();
    result("3.slice-order", format!("{linked:?} (as linked in this profile; never used for precedence)"));
    let mut sorted = linked.clone();
    sorted.sort();
    check(
        "3.slice-complete",
        sorted == ["app", "blog", "theme"],
        format!("{} catalogues registered at link time", linked.len()),
    );

    let explicit = snapshot(&explicit_stack());
    let from_slice = stack_from(catalogue::linked).map(|s| snapshot(&s));
    let from_slice_rev = stack_from(|name| CATALOGUES.iter().rev().copied().find(|c| c.feature == name)).map(|s| snapshot(&s));
    check(
        "3.slice-equals-explicit",
        from_slice.as_ref() == Ok(&explicit) && from_slice_rev.as_ref() == Ok(&explicit),
        format!(
            "{} formatted (locale, id) pairs identical for explicit functions, slice lookup, reversed slice lookup",
            explicit.len()
        ),
    );

    // What precedence by link order would have produced.
    let mut by_link = Stack::new();
    for c in CATALOGUES.iter() {
        by_link = by_link.over(c).expect("parses");
    }
    let by_link = snapshot(&by_link);
    let diff = by_link.iter().zip(&explicit).filter(|(a, b)| a != b).count();
    result(
        "3.link-order-as-precedence",
        format!("stacking in slice order {linked:?} changes {diff} of {} pairs", explicit.len()),
    );

    let missing = stack_from(|name| if name == "theme" { None } else { catalogue::linked(name) }).err();
    let unplaced: Vec<&str> = linked.iter().copied().filter(|f| !LAYERS.iter().any(|(n, _)| n == f)).collect();
    check(
        "3.layer-list-is-checked",
        missing.as_deref() == Some("layer \"theme\" is not linked") && unplaced.is_empty(),
        format!("unlinked layer -> {missing:?}; linked but unplaced catalogues: {unplaced:?}"),
    );

    let on_disk = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../feature-blog/locales/en/blog.ftl"));
    check(
        "3.include_str-embeds-the-file",
        on_disk.as_deref().ok() == Some(feature_blog::CATALOGUE.files[0].source),
        "feature-blog's embedded en source equals locales/en/blog.ftl on disk (include_str! tracks the file)",
    );

    // Syntax errors are found when the app parses, not when the feature compiles.
    let broken = "ok = fine\nbroken = { $\nalso-ok = yes\n";
    let (partial, errors) = match FluentResource::try_new(broken.to_owned()) {
        Ok(r) => (r, Vec::new()),
        Err((r, e)) => (r, e),
    };
    let kinds: Vec<&str> = partial
        .entries()
        .map(|e| match e {
            ast::Entry::Message(m) => m.id.name,
            ast::Entry::Junk { .. } => "<junk>",
            _ => "<other>",
        })
        .collect();
    check(
        "3.syntax-errors-are-runtime-junk",
        errors.len() == 1 && kinds == ["ok", "<junk>", "also-ok"],
        format!("try_new -> Err with {} error(s), partial resource entries {kinds:?}", errors.len()),
    );

    // A CRLF checkout of the same files (git autocrlf) parses to the same
    // formatted messages.
    let crlf: Vec<(&str, Vec<String>)> = [feature_blog::catalogue(), feature_theme::catalogue(), &APP]
        .iter()
        .flat_map(|c| c.files.iter())
        .map(|f| {
            let lf = parse(f.source);
            let crlf = parse(&f.source.replace('\n', "\r\n"));
            let (mut b_lf, mut b_crlf) = (FluentBundle::new(vec![langid(f.locale)]), FluentBundle::new(vec![langid(f.locale)]));
            b_lf.set_use_isolating(false);
            b_crlf.set_use_isolating(false);
            b_lf.add_resource(&lf).expect("no duplicates");
            b_crlf.add_resource(&crlf).expect("no duplicates");
            let args = all_args();
            let diffs = catalogue::ids(&lf)
                .filter(|(_, k)| *k == Kind::Message)
                .filter(|(id, _)| show(&b_lf, id, Some(&args)) != show(&b_crlf, id, Some(&args)))
                .map(|(id, _)| format!("{id}: {:?} vs {:?}", show(&b_lf, id, Some(&args)), show(&b_crlf, id, Some(&args))))
                .collect();
            (f.locale, diffs)
        })
        .collect();
    let crlf_diffs: Vec<String> = crlf.iter().flat_map(|(l, d)| d.iter().map(move |d| format!("{l}:{d}"))).collect();
    check(
        "3.crlf-checkout",
        crlf_diffs.is_empty(),
        format!("{} files re-parsed with CRLF line endings; differences: {crlf_diffs:?}", crlf.len()),
    );
}

fn main() {
    check1();
    check2();
    check3();
    let failures = FAILURES.with(Cell::get);
    println!("SUMMARY: {failures} failure(s)");
    if failures > 0 {
        std::process::exit(1);
    }
}

