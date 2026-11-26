//! # Config protocol research build (Windows MSVC, stable 1.100.0)
//!
//! Can Symfony's configuration protocol be rebuilt from existing Rust crates? Each feature
//! (bundle) owns a config section with defaults and validation rules; other features
//! prepend values into it; the app's file, its profile file and env vars override them;
//! every section is validated before boot with all errors reported; a reference of all
//! options can be generated; config for an unregistered feature is an error.
//!
//! This crate is the app. It drives `config-kernel`, a small protocol built on figment
//! 0.10.19, serde, garde 0.23, serde_ignored 0.1 and schemars 1.2, with three features:
//! `mailer`, `blog` (prepends a sender, a transport and a header into `mailer`, by key and
//! without depending on its crate) and `newsletter` (prepends the same keys, so
//! registration order decides). `variants/` models the same sections and fixtures with
//! confique 0.5.0 and schematic 0.21.3; `cost/` measures build cost. Every command prints
//! one `PASS`/`FAIL`/`RESULT` line per observation and exits with 1 on any `FAIL`.
//!
//! ## Commands
//!
//! Run from this workspace's root directory (`research/config-protocol`).
//!
//! | check | command |
//! |---|---|
//! | 1. merge order and per-node merge rules with figment | `cargo +stable run -p app -- check1` |
//! | 2. every section validated before boot, all errors at once | `cargo +stable run -p app -- check2` |
//! | 3. unknown keys, misspelled and unregistered sections | `cargo +stable run -p app -- check3` |
//! | 4. generated reference of the registered features | `cargo +stable run -p app -- check4` |
//! | 1-4 in one go | `cargo +stable run -p app -- all` |
//! | 1-4 with confique | `cargo +stable run -p variant-confique` |
//! | 1-4 with schematic | `cargo +stable run -p variant-schematic` |
//! | 5. compile time and binary size (about 12 minutes on an idle 24-core machine, longer while other builds run: it waits for quiet) | `cargo +stable run -p measure --release` |
//!
//! Each app check runs in a child process with its own `APP_*` variables (inherited ones
//! are removed): check 1 sets `APP_MAILER__DSN=smtp://env-override:2525` and
//! `APP_BLOG__POSTS_PER_PAGE=25`, check 2 `APP_BLOG__POSTS_PER_PAGE=500`, check 3 the
//! misspelled `APP_BLGO__TITLE` and `APP_MAILER__TIMEOUT_SEC`. By hand:
//! `cargo +stable run -p app -- reference` prints the reference of all three features, and
//! `cargo +stable run -p app -- boot valid prod` starts like an app would
//! (`boot invalid prod` refuses to and prints the report). `measure` takes
//! `-- --runs N` and probe names (`baseline`, `figment`, `figment+ref`, `confique`, ...).
//!
//! ## Crates and fixtures
//!
//! * `kernel` (`config-kernel`): the [`config_kernel::Feature`] trait (root key; one
//!   section type deriving serde, garde and schemars, whose `Default` is the defaults;
//!   per-node merge rules; `prepend`; cross-section `check`), the `Registry`
//!   (registration order, like `bundles.php`), `Sources` (`app.toml`, optional
//!   `app.<profile>.toml`, env prefix) and `load`, which returns TypeId-keyed `Sections`
//!   (like di's `Deps`) or one `Report` of all errors with key paths and origins.
//!   `layering` holds the figment combine modes and the per-node rules; `reference`
//!   renders schemars schemas as commented TOML.
//! * `mailer`, `blog`, `newsletter`: the features. `mailer.transports` has rule Append,
//!   `blog.feeds` rule Replace; `blog` checks that `comments.notify_author` has a
//!   `mailer.from`.
//! * `config/<fixture>/`: `valid`, `invalid`, `type-error`, `unknown`, `blog-only`, each an
//!   `app.toml` and, for the profile `prod`, an `app.prod.toml`.
//! * `variants/confique`, `variants/schematic`: the same sections and fixtures with each
//!   crate's own mechanisms (hand-written root type, prepends as layers or partials).
//! * `cost/{baseline,figment,confique,schematic}`: the same small job with each crate, with
//!   a `reference` feature for the template or schema part; `cost/measure` builds them in
//!   fresh target dirs. Its CPU accounting (a Windows job object) is the only unsafe code.
//!
//! ## What the build demonstrates
//!
//! **1. Merge order.** figment reproduces defaults < prepends < app file < profile file <
//! env, with each value's source kept (`mailer.dsn` "set by env APP_MAILER__DSN",
//! `mailer.from` "set by prepend from `blog`"). Prepends follow Symfony: `prepend` runs in
//! registration order and each result goes in front, so the first registered feature
//! wins (`mailer.from` = blog's; swapping the registration gives newsletter's) and a later
//! feature's list entries come first. A prepend into an unregistered feature is skipped
//! with a note. figment applies one strategy per combine call, and its coalesce rules
//! (figment 0.10.19 `coalesce.rs`) union maps recursively under all four strategies,
//! concatenate lists only under `admerge`/`adjoin`, and otherwise take the incoming
//! (`merge`, `admerge`) or the existing value (`join`, `adjoin`). Applied to every source,
//! all four get the scalars right; `merge`/`join` keep only the topmost list
//! (`transports` = `["smtp-backup"]`, prepended and app entries lost); `admerge`/`adjoin`
//! concatenate every list, so a list meant to be replaced keeps the defaults
//! (`allowed_tags` = `["news","release","rust","release"]`) and the default `"sendmail"`
//! stays in the appended one; none replaces a map (`feeds` keys `atom`, `default`, `rss`).
//! Per-node rules are still expressible on top of figment: the kernel serves each source
//! through two filtering providers (`merge` of everything except Append nodes, `admerge`
//! of the Append nodes), removes Replace nodes from every layer below the topmost one
//! that sets them, and joins the defaults last. That yields Symfony's results
//! (`transports` = `["newsletter-queue","blog-queue","smtp-main","smtp-backup"]`, `feeds` =
//! `{rss}`, `headers` merged key by key with blog's `X-Blog` beating newsletter's) with
//! provenance per list entry and map key. A `join` of another crate's provider acts as a
//! prepend only if no defaults layer precedes it (after one, `mailer.from` stays `""`).
//! confique treats every list and map as one leaf (highest layer replaces it whole:
//! `transports` = `["smtp-backup"]`, `headers` = `{X-Env}`). schematic has per-field merge
//! functions (`append_vec`, `merge_btreemap`; none = replace), but defaults are a layer, so
//! the appended list starts with `"sendmail"`.
//!
//! **2. Validation.** The kernel deserializes and validates every section, runs the
//! cross-section rules, and returns one report: 9 errors from 3 sections, 3 sources
//! (`app.toml`, `app.prod.toml`, env) and one cross-section rule, each with its key path
//! (`mailer.transports[3]`, `blog.feeds.main.path`) and origin. Limit: serde stops at the
//! first type error inside a section, so that section's garde rules cannot run (the
//! type-error fixture reports `blog.posts_per_page = "ten"` but not `blog.title = ""`),
//! other sections are still validated, and cross-section rules are skipped. confique
//! stops at the first failing field of the first failing source (one error; sources load
//! in priority order, keys in sorted order). schematic validates each source on its own
//! and reports all errors of the first failing source (5 from `app.toml`), never reaching
//! later sources; its loader validates the merged result, env included, at the end.
//!
//! **3. Unknown keys.** The kernel reports, in one report with origins and "did you mean"
//! hints (edit distance at most 2, Symfony's threshold): sections no registered feature
//! owns (`newsletter` when it is not registered: "there is no feature able to load the
//! configuration for `newsletter`"), misspelled sections (`mailr`), misspelled keys at
//! any depth, keys from env (`APP_BLGO__TITLE`, `APP_MAILER__TIMEOUT_SEC`) and a key a
//! feature prepends (`reply_too`). It collects them with serde_ignored, because
//! `#[serde(deny_unknown_fields)]` stops at the first one (1 of 3). figment 0.10.19's
//! `extract_inner("mailer")` reports the error path reversed (`reply_too.mailer`), so the
//! kernel uses `focus` + `extract`. confique and schematic deny unknown fields but report
//! only the first, accept any section their hand-written root type lists, and ignore a
//! misspelled env var silently (they read only the names they declare). In confique a
//! prepend built with `layer!` runs field validators, while a struct-literal layer given to
//! `Builder::layer` skips them unless the app calls `Layer::validate`; schematic validates
//! in-memory partials like files.
//!
//! **4. Reference.** The kernel renders each registered section's schemars schema (doc
//! comments, defaults, the garde rules schemars reads: length, range, pattern, inner) plus
//! the merge rules as one commented TOML file, about 230 lines of renderer. The output
//! loads back as config (the only error is the required `mailer.dsn`); custom garde rules
//! and `prefix` do not appear in it. confique's `toml::template` is complete for one type
//! (docs, defaults, env names, "Required!"), but a feature's own template lacks its root
//! key, so a combined reference needs the hand-written root type. schematic can compose a
//! root schema at runtime from per-feature schemas and render it, but its TOML starts with
//! a bare `{}` line (invalid TOML) and only literal defaults reach the schema
//! (`vec!["sendmail"]` renders as `[]`).
//!
//! **5. Cost.** Every `cost/` probe does the same job (two TOML files, env vars,
//! validation, four values printed). Best of 3 cold builds in fresh target dirs on a quiet
//! machine (stable 1.100, 24 logical CPUs; CPU time of every cargo, rustc, build script and
//! linker process), from `cost/measure`:
//!
//! | probe | crates | dev build wall / CPU | release build wall / CPU | release exe | release rebuild CPU |
//! |---|---|---|---|---|---|
//! | serde + toml, merge by hand | 14 | 4.5 s / 11 s | 5.0 s / 16 s | 0.47 MiB | 1.8 s |
//! | confique | 17 | 5.0 s / 15 s | 5.5 s / 22 s | 0.52 MiB | 3.7 s |
//! | confique + template | 17 | 5.1 s / 15 s | 5.8 s / 23 s | 0.55 MiB | 4.1 s |
//! | figment + garde | 36 | 7.8 s / 29 s | 9.1 s / 51 s | 0.93 MiB | 7.9 s |
//! | figment + garde + schemars | 46 | 8.3 s / 39 s | 10.3 s / 71 s | 1.15 MiB | 10.3 s |
//! | schematic | 62 | 9.2 s / 53 s | 11.3 s / 94 s | 0.77 MiB | 6.7 s |
//! | schematic + schema, template | 62 | 9.7 s / 52 s | 11.9 s / 101 s | 1.21 MiB | 9.4 s |
//!
//! confique adds three crates to the baseline (itself, its derive macro and syn 2, since
//! serde_derive 1.0.229 already uses syn 3). figment + garde builds pear with its codegen
//! and syn 2, toml 0.8 with toml_edit, uncased, and garde with compact_str; schematic
//! builds garde with regex, miette, tracing, darling and starbase_styles (dirs,
//! supports-color). For the reference, schemars and serde_json add 10 crates, 20 s of
//! release CPU and 227 KiB; confique's template adds no crate and 30 KiB, schematic's
//! schema and renderer no crate and 452 KiB. On 24 cores wall times differ far less than
//! CPU times. Debug rebuilds after a one-literal edit take 0.6 to 1.0 s for every probe;
//! release rebuilds grow with the generic code instantiated in the edited crate. Other
//! builds on the machine inflate CPU time too (`figment + garde + schemars` release: 84.5 s
//! best of 3 under load, 70.8 s quiet), hence the harness waits for a quiet machine.

#![forbid(unsafe_code)]

mod merge;
mod outcome;
mod reference;
mod unknown;
mod validation;

use std::process::{Command, ExitCode};

use config_kernel::{Registry, Sources};
use feature_blog::Blog;
use feature_mailer::{Mailer, MailerConfig};
use feature_newsletter::Newsletter;

use outcome::{Outcome, config_root};

/// Environment of each check's child process. Every inherited `APP_*` variable
/// is removed first, so the shell cannot change the results.
fn check_env(check: u8) -> &'static [(&'static str, &'static str)] {
    match check {
        1 => &[("APP_MAILER__DSN", "smtp://env-override:2525"), ("APP_BLOG__POSTS_PER_PAGE", "25")],
        2 => &[("APP_BLOG__POSTS_PER_PAGE", "500")],
        3 => &[("APP_BLGO__TITLE", "x"), ("APP_MAILER__TIMEOUT_SEC", "1")],
        _ => &[],
    }
}

/// Runs check `n` in a child process of this executable with its environment.
fn spawn(check: u8) -> bool {
    let exe = std::env::current_exe().expect("path of this executable");
    let mut command = Command::new(exe);
    command.arg("run").arg(check.to_string());
    for (name, _) in std::env::vars_os() {
        if name.to_string_lossy().to_ascii_uppercase().starts_with("APP_") {
            command.env_remove(&name);
        }
    }
    for (name, value) in check_env(check) {
        command.env(name, value);
    }
    command.status().is_ok_and(|s| s.success())
}

fn run(check: u8) -> bool {
    let mut out = Outcome::default();
    match check {
        1 => merge::run(&mut out),
        2 => validation::run(&mut out),
        3 => unknown::run(&mut out),
        4 => reference::run(&mut out),
        _ => out.check(check, false, "no such check"),
    }
    !out.failed
}

/// What an app's start would do: load everything, refuse to boot on errors.
fn boot(dir: &str, profile: Option<&str>) -> bool {
    let registry = Registry::new().add::<Mailer>().add::<Blog>().add::<Newsletter>();
    let sources = Sources::app_files(config_root().join(dir), profile)
        .env("APP_")
        .display_root(config_root());
    match registry.load(&sources) {
        Ok(loaded) => {
            let mailer = loaded.sections.get::<MailerConfig>().expect("mailer registered");
            println!("booted: mailer.dsn = {:?}, mailer.from = {:?}", mailer.dsn, mailer.from);
            true
        }
        Err(report) => {
            eprint!("{report}");
            false
        }
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let ok = match args.as_slice() {
        ["check1"] => spawn(1),
        ["check2"] => spawn(2),
        ["check3"] => spawn(3),
        ["check4"] => spawn(4),
        ["all"] => (1..=4).map(spawn).fold(true, |all, ok| all & ok),
        ["run", n] => run(n.parse().unwrap_or(0)),
        ["boot", dir] => boot(dir, None),
        ["boot", dir, profile] => boot(dir, Some(profile)),
        ["reference"] => {
            print!("{}", Registry::new().add::<Mailer>().add::<Blog>().add::<Newsletter>().reference());
            true
        }
        _ => {
            eprintln!("usage: app check1|check2|check3|check4|all|reference|boot <fixture dir> [profile]");
            false
        }
    };
    if ok { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}
