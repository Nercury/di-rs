//! Runs what has to drive cargo itself (checks 2, 3b and 6), and the app's
//! in-process checks under both build profiles. Every nested command is
//! `cargo +<toolchain> ...` in this workspace with the default target dir.
//! Nested builds never include the runner, whose exe is in use while it runs.
//!
//! * `app`: `cargo run -p app` in debug and in release. Checks 1, 3a, 4 and
//!   5 run in process; the release run shows the disk override ignored.
//! * `order` (check 2): builds `order_fwd`, `order_rev` and `symbol_order`
//!   in the dev, release and release-lto (fat LTO, one codegen unit)
//!   profiles, runs them, and compares raw slice order, registry order and
//!   the rendered page across the builds.
//! * `fixtures` (check 3b): `dup-const-ok` must compile and `dup-const-fail`
//!   must fail with the const assertion's message (E0080); `app --bin
//!   dup_linked` must report the link-time duplicate at startup.
//! * `size` (check 6): the size-probe binaries in release and release-lto,
//!   with minijinja's default features off and on; then sz_minijinja and
//!   sz_hooks_explicit relinked with `/MAP` (maps in `target/size-map/`) to
//!   split the difference by section and by the origin of the code.
//!
//! ```text
//! cargo +stable run -p runner -- app
//! cargo +stable run -p runner -- order
//! cargo +stable run -p runner -- fixtures
//! cargo +stable run -p runner -- size
//! cargo +stable run -p runner                               all four
//! cargo +stable run -p runner -- order --toolchain nightly  any mode, nested builds on nightly
//! ```
#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::env::consts::EXE_SUFFIX;
use std::fmt::Display;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::Instant;

/// Cargo profile and its output directory under `target/`.
const PROFILES: [(&str, &str); 3] = [
    ("dev", "debug"),
    ("release", "release"),
    ("release-lto", "release-lto"),
];

/// The two check-2 binaries; they differ only in the order of their `use`
/// lines (and of their explicit feature list).
const ORDER_BINS: [&str; 2] = ["order_fwd", "order_rev"];

/// The sidebar every build must render (see app check 1).
const SIDEBAR: &str = "author,newsletter,comments-compact,related,recent-comments";

/// symbol_order declares ZZ, AAA, B, A. Declaration order would be
/// "ZZ AAA B A" and alphabetical order "A AAA B ZZ"; v0 symbol names carry a
/// length prefix (1A, 1B, 2ZZ, 3AAA), and rustc emits statics sorted by
/// symbol name.
const SYMBOL_ORDER: &str = "A B ZZ AAA";

const SIZE_BINS: [&str; 4] = [
    "sz_baseline",
    "sz_minijinja",
    "sz_hooks_explicit",
    "sz_hooks_linked",
];

struct Runner {
    toolchain: String,
    root: PathBuf,
    failures: u32,
}

impl Runner {
    fn cargo(&self, args: &[&str]) -> Output {
        let started = Instant::now();
        let out = Command::new("cargo")
            .arg(format!("+{}", self.toolchain))
            .args(args)
            .current_dir(&self.root)
            // The outer `cargo +x run` exports its toolchain; the explicit
            // `+toolchain` argument decides instead.
            .env_remove("RUSTUP_TOOLCHAIN")
            .output()
            .unwrap_or_else(|e| panic!("cannot start cargo: {e}"));
        println!(
            "     $ cargo +{} {}  [{}, {:.1}s]",
            self.toolchain,
            args.join(" "),
            if out.status.success() { "ok" } else { "failed" },
            started.elapsed().as_secs_f64()
        );
        out
    }

    fn exe(&self, profile_dir: &str, bin: &str) -> PathBuf {
        self.root
            .join("target")
            .join(profile_dir)
            .join(format!("{bin}{EXE_SUFFIX}"))
    }

    fn check(&mut self, id: &str, ok: bool, detail: impl Display) {
        if !ok {
            self.failures += 1;
        }
        println!("{} {id}: {detail}", if ok { "PASS" } else { "FAIL" });
    }

    fn result(&self, id: &str, detail: impl Display) {
        println!("RESULT {id}: {detail}");
    }
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// The last `n` non-empty lines, joined.
fn tail(s: &str, n: usize) -> String {
    let lines: Vec<&str> = s.lines().filter(|l| !l.trim().is_empty()).collect();
    lines[lines.len().saturating_sub(n)..].join(" | ")
}

fn run_exe(path: &Path) -> Output {
    Command::new(path)
        .output()
        .unwrap_or_else(|e| panic!("cannot run {}: {e}", path.display()))
}

// ------------------------------------------------------------------ app ---

fn app(r: &mut Runner) {
    let runs: [(&str, &[&str]); 2] = [
        ("debug", &["run", "-q", "-p", "app"]),
        ("release", &["run", "-q", "-p", "app", "--release"]),
    ];
    for (label, args) in runs {
        let out = r.cargo(args);
        let stdout = text(&out.stdout);
        let mut passed = Vec::new();
        let mut failed = 0;
        for line in stdout.lines() {
            if let Some(rest) = line.strip_prefix("PASS ") {
                let id = rest.split(':').next().unwrap_or(rest);
                passed.push(id.to_owned());
                // Check 5 is the profile-dependent one; show it in full.
                if id.starts_with("check5") {
                    println!("     [{label}] {line}");
                }
            } else if line.starts_with("FAIL ") {
                failed += 1;
                println!("     [{label}] {line}");
            }
        }
        if !out.status.success() && failed == 0 {
            println!("     [{label}] {}", tail(&text(&out.stderr), 6));
        }
        r.check(
            &format!("app.{label}"),
            out.status.success() && failed == 0 && !passed.is_empty(),
            format!("{} PASS, {failed} FAIL: {}", passed.len(), passed.join(" ")),
        );
    }
}

// ---------------------------------------------------------------- order ---

/// Features in slice order, from a `feature/name ...` list.
fn feature_sequence(raw: &str) -> String {
    let mut seq: Vec<&str> = Vec::new();
    for item in raw.split_whitespace() {
        let feature = item.split('/').next().unwrap_or(item);
        if seq.last() != Some(&feature) {
            seq.push(feature);
        }
    }
    seq.join(",")
}

fn order(r: &mut Runner) {
    // "<profile> <bin> <key>" -> value, from the binaries' ORDER lines.
    let mut data: BTreeMap<String, String> = BTreeMap::new();
    for (profile, dir) in PROFILES {
        let out = r.cargo(&[
            "build",
            "-q",
            "-p",
            "app",
            "--bin",
            "order_fwd",
            "--bin",
            "order_rev",
            "--bin",
            "symbol_order",
            "--profile",
            profile,
        ]);
        if !out.status.success() {
            r.check("check2.build", false, tail(&text(&out.stderr), 8));
            return;
        }
        for bin in ["order_fwd", "order_rev", "symbol_order"] {
            let run = run_exe(&r.exe(dir, bin));
            for line in text(&run.stdout).lines() {
                let Some((b, kv)) = line.strip_prefix("ORDER ").and_then(|l| l.split_once(' '))
                else {
                    continue;
                };
                if let Some((k, v)) = kv.split_once('=') {
                    data.insert(format!("{profile} {b} {k}"), v.to_owned());
                }
            }
        }
    }
    let get = |profile: &str, bin: &str, key: &str| {
        data.get(&format!("{profile} {bin} {key}"))
            .cloned()
            .unwrap_or_default()
    };

    // Raw slice order: what the linker produced.
    let mut by_raw: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (profile, _) in PROFILES {
        for bin in ORDER_BINS {
            let raw = get(profile, bin, "linked.raw");
            r.result(
                &format!("check2.raw.{profile}.{bin}"),
                format!("features {}: {raw}", feature_sequence(&raw)),
            );
            by_raw
                .entry(raw)
                .or_default()
                .push(format!("{profile}/{bin}"));
        }
    }
    r.check(
        "check2.raw-order-differs",
        by_raw.len() > 1,
        format!(
            "{} distinct linkme slice orders over 6 builds: {}",
            by_raw.len(),
            by_raw
                .iter()
                .map(|(raw, builds)| format!(
                    "[{}] in {}",
                    feature_sequence(raw),
                    builds.join(", ")
                ))
                .collect::<Vec<_>>()
                .join("; ")
        ),
    );
    for (profile, _) in PROFILES {
        r.result(
            &format!("check2.use-order.{profile}"),
            format!(
                "use blog, comments, related -> slice [{}]; use related, comments, blog -> slice [{}]",
                feature_sequence(&get(profile, "order_fwd", "linked.raw")),
                feature_sequence(&get(profile, "order_rev", "linked.raw")),
            ),
        );
    }
    r.result(
        "check2.explicit.raw",
        format!(
            "call order, order_fwd: [{}]; order_rev: [{}]",
            feature_sequence(&get("dev", "order_fwd", "explicit.raw")),
            feature_sequence(&get("dev", "order_rev", "explicit.raw")),
        ),
    );

    // What the registry and the page make of it: one value each across all
    // 12 (profile, binary, registration mode) combinations.
    let mut sorted: BTreeMap<String, usize> = BTreeMap::new();
    let mut pages: BTreeMap<String, usize> = BTreeMap::new();
    let mut errors = Vec::new();
    for (profile, _) in PROFILES {
        for bin in ORDER_BINS {
            for mode in ["linked", "explicit"] {
                let error = get(profile, bin, &format!("{mode}.error"));
                if !error.is_empty() {
                    errors.push(format!("{profile}/{bin}/{mode}: {error}"));
                }
                *sorted
                    .entry(get(profile, bin, &format!("{mode}.sorted")))
                    .or_default() += 1;
                let page = format!(
                    "html {} sidebar {}",
                    get(profile, bin, &format!("{mode}.html")),
                    get(profile, bin, &format!("{mode}.sidebar"))
                );
                *pages.entry(page).or_default() += 1;
            }
        }
    }
    r.check(
        "check2.registry-order-identical",
        errors.is_empty() && sorted.len() == 1 && sorted.values().all(|&n| n == 12),
        format!(
            "{} distinct registry order(s) over 12 renders{}: {}",
            sorted.len(),
            if errors.is_empty() {
                String::new()
            } else {
                format!(", errors {errors:?}")
            },
            sorted.keys().cloned().collect::<Vec<_>>().join(" || ")
        ),
    );
    r.check(
        "check2.page-identical",
        pages.len() == 1
            && pages
                .keys()
                .all(|p| p.ends_with(&format!("sidebar {SIDEBAR}"))),
        format!(
            "{} distinct page(s) over 12 renders (FNV-1a/length of the HTML): {}",
            pages.len(),
            pages.keys().cloned().collect::<Vec<_>>().join(" || ")
        ),
    );

    // Inside one crate: symbol-name order, in every profile.
    let symbol: Vec<String> = PROFILES
        .iter()
        .map(|(profile, _)| format!("{profile}: {}", get(profile, "symbol_order", "raw")))
        .collect();
    r.check(
        "check2.symbol-order",
        PROFILES
            .iter()
            .all(|(profile, _)| get(profile, "symbol_order", "raw") == SYMBOL_ORDER),
        format!(
            "statics declared ZZ, AAA, B, A in one crate read back as {} (length-prefixed symbol names 1A 1B 2ZZ 3AAA)",
            symbol.join("; ")
        ),
    );
}

// ------------------------------------------------------------- fixtures ---

fn fixtures(r: &mut Runner) {
    let ok = r.cargo(&["build", "-q", "-p", "dup-const-ok"]);
    let line = if ok.status.success() {
        text(&run_exe(&r.exe("debug", "dup-const-ok")).stdout)
            .trim()
            .to_owned()
    } else {
        tail(&text(&ok.stderr), 6)
    };
    r.check(
        "check3.const.control",
        ok.status.success() && line.contains("no duplicate contribution names"),
        format!("dup-const-ok compiles: {line}"),
    );

    let fail = r.cargo(&["build", "-q", "-p", "dup-const-fail"]);
    let stderr = text(&fail.stderr);
    let error = stderr
        .lines()
        .find(|l| l.starts_with("error["))
        .unwrap_or("<no error line>");
    r.check(
        "check3.const.duplicate",
        !fail.status.success()
            && error.starts_with("error[E0080]")
            && error.contains(
                "duplicate contribution \"blog.post.sidebar/comments\" in features comments and dup",
            ),
        format!("dup-const-fail does not compile: {error}"),
    );

    let linked = r.cargo(&["build", "-q", "-p", "app", "--bin", "dup_linked"]);
    if !linked.status.success() {
        r.check(
            "check3.linked.duplicate",
            false,
            tail(&text(&linked.stderr), 6),
        );
        return;
    }
    let run = run_exe(&r.exe("debug", "dup_linked"));
    let stdout = text(&run.stdout);
    for line in stdout.lines().filter(|l| l.starts_with("RESULT ")) {
        println!("     {line}");
    }
    let verdict = stdout
        .lines()
        .find(|l| l.contains("check3.linked-duplicate"))
        .unwrap_or("<no verdict line>");
    r.check(
        "check3.linked.duplicate",
        run.status.success() && verdict.starts_with("PASS"),
        format!("app --bin dup_linked builds, links, and fails at startup: {verdict}"),
    );
}

// ----------------------------------------------------------------- size ---

fn kib(bytes: u64) -> String {
    format!("{:.1} KiB", bytes as f64 / 1024.0)
}

fn delta(new: u64, old: u64) -> String {
    let d = new as i64 - old as i64;
    format!(
        "{}{} ({:+.1}%)",
        if d >= 0 { "+" } else { "-" },
        kib(d.unsigned_abs()),
        d as f64 * 100.0 / old as f64
    )
}

/// Section totals and code bytes by origin, read from an MSVC linker map
/// (`/MAP`). The map lists every public and static symbol with its address
/// but no size, so a code symbol's size is the gap to the next address in
/// the code section (alignment padding included).
#[derive(Default)]
struct MapSummary {
    sections: BTreeMap<&'static str, u64>,
    code: BTreeMap<&'static str, u64>,
    symbols: BTreeMap<String, u64>,
}

const SECTION_GROUPS: [&str; 5] = [".text", ".rdata", ".data", ".pdata", ".xdata"];

/// Crates whose types or functions make a symbol part of the hooks layer.
const HOOKS_CRATES: [&str; 6] = [
    "hooks_core",
    "app_config",
    "feature_blog",
    "feature_comments",
    "feature_related",
    "sz_hooks_explicit",
];

/// The crate a v0 symbol's path starts in: the first crate root
/// `Cs<disambiguator>_<len><name>`. Generic instances name the crate that
/// defines the item (`alloc` for a `BTreeMap` method over hooks-core types).
fn first_crate(symbol: &str) -> Option<&str> {
    if !symbol.starts_with("_R") {
        return None;
    }
    let mut rest = symbol;
    while let Some(at) = rest.find("Cs") {
        let after = &rest[at + 2..];
        if let Some(end) = after.find('_') {
            let (disambiguator, tail) = after.split_at(end);
            let tail = &tail[1..];
            let digits = tail.bytes().take_while(u8::is_ascii_digit).count();
            if disambiguator.bytes().all(|b| b.is_ascii_alphanumeric())
                && digits > 0
                && let Ok(len) = tail[..digits].parse::<usize>()
                && let Some(name) = tail.get(digits..digits + len)
            {
                return Some(name);
            }
        }
        rest = &rest[at + 2..];
    }
    None
}

fn origin(symbol: &str) -> &'static str {
    if symbol.starts_with("?dtor$") {
        // MSVC unwind funclets: drop code that runs while a panic unwinds.
        return "unwind cleanup funclets";
    }
    let hooks = HOOKS_CRATES.iter().any(|c| symbol.contains(c));
    match first_crate(symbol) {
        Some("hooks_core") => "hooks-core functions",
        Some("minijinja") if hooks => "minijinja generics instantiated for hooks-core closures",
        Some("minijinja") => "minijinja functions",
        Some("alloc" | "core" | "std") if hooks => "std generics instantiated for hooks types",
        Some("alloc" | "core" | "std") => "std/core/alloc, other",
        Some(_) => "other Rust",
        None => "non-Rust (CRT, compiler support)",
    }
}

fn parse_map(text: &str) -> MapSummary {
    let mut summary = MapSummary::default();
    let mut in_symbols = false;
    let mut code: Vec<(u64, &str)> = Vec::new();
    for line in text.lines() {
        if line.contains("Publics by Value") || line.contains("Static symbols") {
            in_symbols = true;
            continue;
        }
        let mut fields = line.split_whitespace();
        let (Some(address), Some(second)) = (fields.next(), fields.next()) else {
            continue;
        };
        let Some((section, offset)) = address.split_once(':') else {
            continue;
        };
        let (Ok(section), Ok(offset)) = (
            u32::from_str_radix(section, 16),
            u64::from_str_radix(offset, 16),
        ) else {
            continue;
        };
        if !in_symbols {
            // `0001:00000000 000cfcf0H .text CODE`
            let (Some(len), Some(name)) = (second.strip_suffix('H'), fields.next()) else {
                continue;
            };
            let (Ok(len), Some(group)) = (
                u64::from_str_radix(len, 16),
                SECTION_GROUPS.iter().find(|g| name.starts_with(*g)),
            ) else {
                continue;
            };
            *summary.sections.entry(group).or_default() += len;
        } else if section == 1 {
            code.push((offset, second));
        }
    }
    code.sort_unstable();
    code.dedup_by_key(|(offset, _)| *offset);
    for pair in code.windows(2) {
        let ((offset, name), (next, _)) = (pair[0], pair[1]);
        let size = next - offset;
        *summary.code.entry(origin(name)).or_default() += size;
        summary.symbols.insert(name.to_owned(), size);
    }
    summary
}

/// Links sz_minijinja and sz_hooks_explicit (release, no minijinja
/// features) with `/MAP` and splits the size difference by origin.
fn size_breakdown(r: &mut Runner) {
    if !cfg!(target_env = "msvc") {
        r.result(
            "check6.breakdown",
            "skipped: needs the MSVC linker's /MAP output",
        );
        return;
    }
    let dir = r.root.join("target").join("size-map");
    if let Err(e) = fs::create_dir_all(&dir) {
        r.check(
            "check6.breakdown",
            false,
            format!("cannot create {}: {e}", dir.display()),
        );
        return;
    }
    let mut maps = Vec::new();
    for bin in ["sz_minijinja", "sz_hooks_explicit"] {
        let map = dir.join(format!("{bin}.map"));
        let link_arg = format!("link-arg=/MAP:{}", map.display());
        let out = r.cargo(&[
            "rustc",
            "-q",
            "-p",
            "size-probe",
            "--bin",
            bin,
            "--profile",
            "release",
            "--",
            "-C",
            &link_arg,
        ]);
        match fs::read_to_string(&map) {
            Ok(text) if out.status.success() => maps.push(parse_map(&text)),
            _ => {
                r.check("check6.breakdown", false, tail(&text(&out.stderr), 6));
                return;
            }
        }
    }
    let (a, b) = (&maps[0], &maps[1]);
    let sections: Vec<String> = SECTION_GROUPS
        .iter()
        .map(|g| {
            let (x, y) = (
                a.sections.get(g).copied().unwrap_or(0),
                b.sections.get(g).copied().unwrap_or(0),
            );
            format!("{g} {x} -> {y} ({:+})", y as i64 - x as i64)
        })
        .collect();
    r.result(
        "check6.breakdown.sections",
        format!(
            "release, no minijinja features, sz_minijinja -> sz_hooks_explicit, bytes: {}",
            sections.join(" | ")
        ),
    );
    let mut origins: Vec<(&str, i64)> = a
        .code
        .keys()
        .chain(b.code.keys())
        .map(|k| {
            let d = b.code.get(k).copied().unwrap_or(0) as i64
                - a.code.get(k).copied().unwrap_or(0) as i64;
            (*k, d)
        })
        .collect();
    origins.sort_by_key(|&(k, d)| (std::cmp::Reverse(d), k));
    origins.dedup();
    r.result(
        "check6.breakdown.code",
        format!(
            "growth of code bytes by origin: {}",
            origins
                .iter()
                .map(|(k, d)| format!("{k} {d:+}"))
                .collect::<Vec<_>>()
                .join(" | ")
        ),
    );
    let mut new: Vec<(u64, &str)> = b
        .symbols
        .iter()
        .filter(|(name, _)| !a.symbols.contains_key(*name))
        .map(|(name, size)| (*size, name.as_str()))
        .collect();
    new.sort_unstable_by(|x, y| y.cmp(x));
    for (size, name) in new.iter().take(6) {
        let short: String = name.chars().take(110).collect();
        r.result(
            "check6.breakdown.largest-new-symbol",
            format!("{size} B {short}"),
        );
    }
}

fn size(r: &mut Runner) {
    for (profile, dir) in [("release", "release"), ("release-lto", "release-lto")] {
        for full in [false, true] {
            let variant = format!(
                "{profile}.{}",
                if full {
                    "minijinja-default-features"
                } else {
                    "minijinja-no-features"
                }
            );
            let mut args = vec![
                "build",
                "-q",
                "-p",
                "size-probe",
                "--bins",
                "--profile",
                profile,
            ];
            if full {
                args.extend(["--features", "full"]);
            }
            let out = r.cargo(&args);
            if !out.status.success() {
                r.check(
                    &format!("check6.build.{variant}"),
                    false,
                    tail(&text(&out.stderr), 6),
                );
                continue;
            }
            let mut bytes = BTreeMap::new();
            let mut stdout = BTreeMap::new();
            for bin in SIZE_BINS {
                let exe = r.exe(dir, bin);
                let len = fs::metadata(&exe).map(|m| m.len()).unwrap_or(0);
                bytes.insert(bin, len);
                stdout.insert(bin, text(&run_exe(&exe).stdout));
            }
            let page = &stdout["sz_minijinja"];
            r.check(
                &format!("check6.same-page.{variant}"),
                stdout["sz_baseline"].trim() == "baseline"
                    && page.contains("<aside>")
                    && stdout["sz_hooks_explicit"] == *page
                    && stdout["sz_hooks_linked"] == *page,
                format!(
                    "sz_minijinja, sz_hooks_explicit and sz_hooks_linked print the same {}-byte page",
                    page.len()
                ),
            );
            let (base, mj) = (bytes["sz_baseline"], bytes["sz_minijinja"]);
            let (explicit, linked) = (bytes["sz_hooks_explicit"], bytes["sz_hooks_linked"]);
            r.result(
                &format!("check6.size.{variant}"),
                format!(
                    "baseline {} ({base} B) | minijinja {} ({mj} B, {} over baseline) | hooks explicit {} ({explicit} B, {} over minijinja) | hooks linked {} ({linked} B, {} over minijinja)",
                    kib(base),
                    kib(mj),
                    delta(mj, base),
                    kib(explicit),
                    delta(explicit, mj),
                    kib(linked),
                    delta(linked, mj),
                ),
            );
        }
    }
    size_breakdown(r);
}

fn main() {
    let mut mode = String::from("all");
    let mut toolchain = String::from("stable");
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--toolchain" => match args.next() {
                Some(t) => toolchain = t,
                None => {
                    eprintln!("--toolchain needs a value");
                    std::process::exit(2);
                }
            },
            "all" | "app" | "order" | "fixtures" | "size" => mode = arg,
            other => {
                eprintln!("unknown argument {other:?}; modes: all app order fixtures size");
                std::process::exit(2);
            }
        }
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("runner sits inside the workspace")
        .to_path_buf();
    let version = Command::new("rustc")
        .args([format!("+{toolchain}").as_str(), "--version"])
        .env_remove("RUSTUP_TOOLCHAIN")
        .output()
        .map(|o| text(&o.stdout).trim().to_owned())
        .unwrap_or_else(|e| format!("<rustc +{toolchain} failed: {e}>"));
    println!("template-slots runner: mode {mode}, nested builds with {version}");

    let mut r = Runner {
        toolchain,
        root,
        failures: 0,
    };
    let all = mode == "all";
    if all || mode == "app" {
        app(&mut r);
    }
    if all || mode == "order" {
        order(&mut r);
    }
    if all || mode == "fixtures" {
        fixtures(&mut r);
    }
    if all || mode == "size" {
        size(&mut r);
    }
    println!("SUMMARY: {} failure(s)", r.failures);
    if r.failures > 0 {
        std::process::exit(1);
    }
}
