//! Checks that need more than one compilation. Each mode runs nested
//! `cargo build`s of this workspace with the cargo that started the probe
//! (`CARGO`; rustup's `RUSTUP_TOOLCHAIN` is inherited, so `+stable` carries
//! over), reads cargo's JSON messages (which crates were recompiled, where the
//! executables are) and prints PASS/FAIL/RESULT lines.
//!
//! ```text
//! cargo +stable run -p probe -- fail      check 4: what is caught at compile time
//! cargo +stable run -p probe -- rebuild   check 4: is a locale file change picked up by `cargo build`
//! cargo +stable run -p probe -- size      check 5: release binary size per library
//! cargo +stable run -p probe -- all       the three in sequence
//! ```
//!
//! `fail`:
//! * i18n-embed-fl must-not-compile pair: `fl-control` compiles; `fl-typo`,
//!   which differs only in a misspelled message id and argument name, fails
//!   with fl!'s two validation messages.
//! * fl! validation is only as fresh as the last compilation: fl! reads
//!   `en/blog.ftl` without registering it with cargo, so renaming a message in
//!   the file leaves `fl-control` fresh; forcing a recompilation reports it.
//! * Syntax errors in a locale file: an FTL error compiles with every library
//!   and surfaces at runtime (or not at all); a YAML error is a rust-i18n
//!   compile error.
//!
//! `rebuild`, in the dev and release profiles, with the `subject` binary:
//! edit an existing message, add a new locale file, then force recompilation
//! of the blog crates. After each step: which blog crates cargo recompiled,
//! and what `subject` prints per library. `rust-i18n-tracked` is the same
//! YAML read by a crate whose build script prints
//! `cargo::rerun-if-changed=../blog/locales`.
//!
//! `size`: builds `cost`'s `size-*` binaries with the `release` and
//! `release-lto` profiles, checks what they print and reports file sizes
//! against `size-baseline` (std only). On MSVC debug info lives in separate
//! `.pdb` files, which are not counted. The release binaries are then relinked
//! with `/MAP` (`cargo rustc ... -- -Clink-arg=/MAP:...`, maps in
//! `target/probe-maps`) to attribute their code to crates.
//!
//! Locale files are edited in place. Before its first change each file is
//! copied to `target/probe-backup`, and every step restores what it changed
//! when it ends, also on panic. A run that was killed is repaired at the start
//! of the next run.
#![forbid(unsafe_code)]

use std::cell::Cell;
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fmt::Display;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::SystemTime;

use serde_json::Value;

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

fn yes(b: bool) -> &'static str {
    if b { "yes" } else { "no" }
}

// ---------------------------------------------------------------------------
// Workspace files the probes edit or touch.
// ---------------------------------------------------------------------------

const BLOG_FTL: &str = "feature-blog/locales/en/blog.ftl";
const BLOG_YML: &str = "compare/rust-i18n/blog/locales/en.yml";
const FR_FTL: &str = "feature-blog/locales/fr/blog.ftl";
const FR_YML: &str = "compare/rust-i18n/blog/locales/fr.yml";
const FL_CONTROL_SRC: &str = "compare/i18n-embed/fl-control/src/lib.rs";
const RUST_I18N_BLOG_SRC: &str = "compare/rust-i18n/blog/src/lib.rs";

/// Library (as `subject` names it), the crate that embeds the library's
/// locale files, and that crate's root source file. `rust-i18n-tracked` reads
/// rust-i18n-blog's files from a crate whose build script registers the
/// locale directory with cargo (`cargo::rerun-if-changed`).
const LIBS: [(&str, &str, &str); 5] = [
    ("fluent-bundle", "feature_blog", "feature-blog/src/lib.rs"),
    ("fluent-templates", "fluent_templates_blog", "compare/fluent-templates/blog/src/lib.rs"),
    ("i18n-embed", "i18n_embed_blog", "compare/i18n-embed/blog/src/lib.rs"),
    ("rust-i18n", "rust_i18n_blog", RUST_I18N_BLOG_SRC),
    ("rust-i18n-tracked", "rust_i18n_blog_tracked", "compare/rust-i18n/blog-tracked/src/lib.rs"),
];

/// Root sources of every crate that reads the edited locale files. Restoring
/// a file does not make cargo recompile the crates that read it without
/// telling cargo (rust-i18n-blog, i18n-embed-blog in dev, fl-control): their
/// artifacts would keep the edited text. Touching these after each restore
/// makes the next build recompile them from the restored files.
const READERS: [&str; 6] = [LIBS[0].2, LIBS[1].2, LIBS[2].2, LIBS[3].2, LIBS[4].2, FL_CONTROL_SRC];

fn root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().expect("probe is a workspace member")
}

fn path(rel: &str) -> PathBuf {
    root().join(rel)
}

/// Sets the modification time of `rel` to now. Cargo decides freshness by
/// comparing the mtimes of the files in a crate's dep-info, so this forces a
/// recompilation of the crate without changing its source.
fn touch(rel: &str) {
    fs::File::options()
        .write(true)
        .open(path(rel))
        .and_then(|f| f.set_modified(SystemTime::now()))
        .unwrap_or_else(|e| panic!("touch {rel}: {e}"));
}

// ---------------------------------------------------------------------------
// Nested cargo builds.
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
enum Profile {
    Dev,
    Release,
    ReleaseLto,
}

impl Profile {
    fn name(self) -> &'static str {
        match self {
            Profile::Dev => "dev",
            Profile::Release => "release",
            Profile::ReleaseLto => "release-lto",
        }
    }

    fn flags(self) -> &'static [&'static str] {
        match self {
            Profile::Dev => &[],
            Profile::Release => &["--release"],
            Profile::ReleaseLto => &["--profile", "release-lto"],
        }
    }
}

struct Artifact {
    target: String,
    fresh: bool,
    executable: Option<PathBuf>,
}

struct Build {
    ok: bool,
    stderr: String,
    artifacts: Vec<Artifact>,
}

impl Build {
    /// Whether cargo reused `target` without compiling it; `None` if the
    /// target was not part of the build (or the build stopped before it).
    fn fresh(&self, target: &str) -> Option<bool> {
        self.artifacts.iter().find(|a| a.target == target).map(|a| a.fresh)
    }

    fn recompiled(&self, target: &str) -> bool {
        self.fresh(target) == Some(false)
    }

    fn all_fresh(&self) -> bool {
        self.artifacts.iter().all(|a| a.fresh)
    }

    fn exe(&self, target: &str) -> &Path {
        self.artifacts
            .iter()
            .find(|a| a.target == target)
            .and_then(|a| a.executable.as_deref())
            .unwrap_or_else(|| panic!("build produced no executable `{target}`"))
    }

    /// The first rendered diagnostic line containing `needle`, or the first
    /// `error` line, with the workspace path shortened to `.`.
    fn error_line(&self, needle: &str) -> String {
        let mut lines = self.stderr.lines().map(str::trim);
        lines
            .clone()
            .find(|l| l.contains(needle))
            .or_else(|| lines.find(|l| l.starts_with("error")))
            .unwrap_or("<no error output>")
            .replace(&root().display().to_string(), ".")
    }
}

fn cargo() -> Command {
    let program = std::env::var_os("CARGO").unwrap_or_else(|| OsString::from("cargo"));
    let mut cmd = Command::new(program);
    cmd.current_dir(root());
    // `cargo run` described the probe package in these; the nested builds
    // describe their own packages.
    for (key, _) in std::env::vars_os() {
        let Some(k) = key.to_str() else { continue };
        if k.starts_with("CARGO_PKG_")
            || matches!(
                k,
                "CARGO_MANIFEST_DIR" | "CARGO_MANIFEST_PATH" | "CARGO_PRIMARY_PACKAGE" | "CARGO_BIN_NAME" | "CARGO_CRATE_NAME"
            )
        {
            cmd.env_remove(&key);
        }
    }
    cmd
}

/// `cargo build <profile flags> <args>`: JSON artifact messages on stdout,
/// diagnostics rendered as text on stderr.
fn build(profile: Profile, args: &[&str]) -> Build {
    let out = cargo()
        .arg("build")
        .args(profile.flags())
        .args(args)
        .args(["--message-format=json-render-diagnostics", "--color=never"])
        .output()
        .expect("cargo runs");
    let artifacts = String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .filter(|v| v["reason"] == "compiler-artifact")
        .map(|v| Artifact {
            target: v["target"]["name"].as_str().unwrap_or_default().to_owned(),
            fresh: v["fresh"].as_bool().unwrap_or(false),
            executable: v["executable"].as_str().map(PathBuf::from),
        })
        .collect();
    Build {
        ok: out.status.success(),
        stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
        artifacts,
    }
}

// ---------------------------------------------------------------------------
// The subject binary's report.
// ---------------------------------------------------------------------------

/// `subject`'s output: library -> the rest of its `LIB <library> ...` line.
struct Seen(BTreeMap<String, String>);

fn run_subject(b: &Build) -> Seen {
    let out = Command::new(b.exe("subject")).output().expect("subject runs");
    Seen(
        String::from_utf8_lossy(&out.stdout)
            .lines()
            .filter_map(|l| l.strip_prefix("LIB "))
            .filter_map(|l| l.split_once(' '))
            .map(|(lib, rest)| (lib.to_owned(), rest.to_owned()))
            .collect(),
    )
}

impl Seen {
    fn line(&self, lib: &str) -> &str {
        self.0.get(lib).map_or("<no line>", String::as_str)
    }

    /// `en`, `fr` (quoted values) or `locales` (unquoted, last).
    fn field(&self, lib: &str, name: &str) -> Option<&str> {
        let line = self.0.get(lib)?;
        let key = format!("{name}=");
        let start = line.match_indices(&key).find(|(i, _)| *i == 0 || line.as_bytes()[i - 1] == b' ')?.0 + key.len();
        let rest = &line[start..];
        match rest.strip_prefix('"') {
            Some(quoted) => quoted.split('"').next(),
            None => rest.split(' ').next(),
        }
    }
}

// ---------------------------------------------------------------------------
// In-place edits with backups.
// ---------------------------------------------------------------------------

fn backup_dir() -> PathBuf {
    root().join("target").join("probe-backup")
}

enum Entry {
    /// An existing file; its original bytes are in `<backup>/<n>.orig`.
    Changed(PathBuf, usize),
    Created(PathBuf),
    CreatedDir(PathBuf),
}

impl Entry {
    fn encode(&self) -> String {
        match self {
            Entry::Changed(p, n) => format!("changed\t{n}\t{}", p.display()),
            Entry::Created(p) => format!("created\t{}", p.display()),
            Entry::CreatedDir(p) => format!("dir\t{}", p.display()),
        }
    }

    fn decode(line: &str) -> Option<Entry> {
        let mut parts = line.split('\t');
        match parts.next()? {
            "changed" => {
                let n = parts.next()?.parse().ok()?;
                Some(Entry::Changed(parts.next()?.into(), n))
            }
            "created" => Some(Entry::Created(parts.next()?.into())),
            "dir" => Some(Entry::CreatedDir(parts.next()?.into())),
            _ => None,
        }
    }

    fn undo(&self) {
        match self {
            Entry::Changed(p, n) => {
                let original = fs::read(backup_dir().join(format!("{n}.orig"))).expect("backup readable");
                fs::write(p, original).expect("restore file");
            }
            Entry::Created(p) => {
                let _ = fs::remove_file(p);
            }
            Entry::CreatedDir(p) => {
                let _ = fs::remove_dir(p);
            }
        }
    }
}

/// Locale-file changes that are undone when the value is dropped.
struct Edits {
    entries: Vec<Entry>,
}

impl Edits {
    fn new() -> Self {
        fs::create_dir_all(backup_dir()).expect("create backup dir");
        Edits { entries: Vec::new() }
    }

    fn record(&mut self, entry: Entry) {
        let mut manifest = fs::File::options()
            .create(true)
            .append(true)
            .open(backup_dir().join("manifest.txt"))
            .expect("open backup manifest");
        writeln!(manifest, "{}", entry.encode()).expect("write backup manifest");
        self.entries.push(entry);
    }

    fn back_up(&mut self, p: &Path) {
        if self.entries.iter().any(|e| matches!(e, Entry::Changed(q, _) if q == p)) {
            return;
        }
        let n = self.entries.len();
        fs::copy(p, backup_dir().join(format!("{n}.orig"))).expect("back up file");
        self.record(Entry::Changed(p.to_owned(), n));
    }

    /// Replaces the single occurrence of `from` in `rel` with `to`.
    fn replace(&mut self, rel: &str, from: &str, to: &str) {
        let p = path(rel);
        let text = fs::read_to_string(&p).expect("locale file readable");
        assert_eq!(text.matches(from).count(), 1, "{rel} must contain {from:?} exactly once");
        self.back_up(&p);
        fs::write(&p, text.replacen(from, to, 1)).expect("write locale file");
    }

    fn append(&mut self, rel: &str, extra: &str) {
        let p = path(rel);
        let text = fs::read_to_string(&p).expect("locale file readable");
        self.back_up(&p);
        fs::write(&p, text + extra).expect("write locale file");
    }

    fn create(&mut self, rel: &str, content: &str) {
        let p = path(rel);
        assert!(!p.exists(), "{rel} must not exist yet");
        let mut missing: Vec<PathBuf> = p.ancestors().skip(1).take_while(|d| !d.exists()).map(Path::to_owned).collect();
        missing.reverse();
        for dir in missing {
            fs::create_dir(&dir).expect("create locale dir");
            self.record(Entry::CreatedDir(dir));
        }
        self.record(Entry::Created(p.clone()));
        fs::write(&p, content).expect("write new locale file");
    }

    fn restore(&mut self) {
        let changed = !self.entries.is_empty();
        for entry in self.entries.drain(..).rev() {
            entry.undo();
        }
        let _ = fs::remove_dir_all(backup_dir());
        if changed {
            READERS.iter().for_each(|src| touch(src));
        }
    }

    /// Undoes the changes a killed run left behind; returns how many.
    fn recover() -> usize {
        let Ok(manifest) = fs::read_to_string(backup_dir().join("manifest.txt")) else {
            return 0;
        };
        let entries: Vec<Entry> = manifest.lines().filter_map(Entry::decode).collect();
        for entry in entries.iter().rev() {
            entry.undo();
        }
        let _ = fs::remove_dir_all(backup_dir());
        READERS.iter().for_each(|src| touch(src));
        entries.len()
    }
}

impl Drop for Edits {
    fn drop(&mut self) {
        self.restore();
    }
}

// ---------------------------------------------------------------------------
// fail: what is caught at compile time.
// ---------------------------------------------------------------------------

fn fail() {
    let control = build(Profile::Dev, &["-p", "fl-control"]);
    check(
        "4.fl.control-compiles",
        control.ok,
        "fl-control: fl!(LOADER, \"blog-read-more\") and fl!(LOADER, \"blog-published\", author = ..) against en/blog.ftl",
    );
    let typo = build(Profile::Dev, &["-p", "fl-typo"]);
    const ID: &str = "fl!() `message_id` validation failed. `message_id` of \"blog-read-mor\" does not exist in the `fallback_language` (\"en\")";
    const ARG: &str = "fl!() argument `autor` does not exist in the fluent message. Available arguments: `author`.";
    check(
        "4.fl.typo-rejected",
        !typo.ok && typo.stderr.contains(ID) && typo.stderr.contains(ARG),
        format!("fl-typo fails with {ID:?} and {ARG:?}; {:?}", typo.error_line("could not compile")),
    );

    {
        let mut edits = Edits::new();
        edits.replace(BLOG_FTL, "blog-read-more =", "blog-read-more-renamed =");
        let stale = build(Profile::Dev, &["-p", "fl-control"]);
        check(
            "4.fl.stale-after-ftl-edit",
            stale.ok && stale.fresh("fl_control") == Some(true),
            "en/blog.ftl renamed blog-read-more; `cargo build -p fl-control` succeeds without recompiling, \
             because fl! reads the file without registering it with cargo",
        );
        touch(FL_CONTROL_SRC);
        let forced = build(Profile::Dev, &["-p", "fl-control"]);
        check(
            "4.fl.recompile-revalidates",
            !forced.ok && forced.stderr.contains("`message_id` of \"blog-read-more\" does not exist"),
            format!("after touching fl-control/src/lib.rs: {:?}", forced.error_line("validation failed")),
        );
    }
    check("4.fl.restored", build(Profile::Dev, &["-p", "fl-control"]).ok, "file restored, fl-control compiles again");

    {
        let mut edits = Edits::new();
        edits.append(BLOG_FTL, "\nprobe-broken = { $\n");
        // Recompile every crate that reads the file, whether cargo tracks it or not.
        for (_, _, src) in LIBS {
            touch(src);
        }
        touch(FL_CONTROL_SRC);
        let b = build(Profile::Dev, &["-p", "subject", "-p", "fl-control"]);
        check(
            "4.syntax.ftl.compiles",
            b.ok && ["feature_blog", "fluent_templates_blog", "i18n_embed_blog", "fl_control"].iter().all(|t| b.recompiled(t)),
            format!(
                "en/blog.ftl ends with `probe-broken = {{ $`; every FTL crate recompiles without error (fl! loads the \
                 partial resource): {}",
                b.error_line("error")
            ),
        );
        if b.ok {
            let seen = run_subject(&b);
            check(
                "4.syntax.ftl.fluent-bundle",
                seen.line("fluent-bundle").starts_with("error="),
                format!("this build's Stack refuses the catalogue at startup: {}", seen.line("fluent-bundle")),
            );
            check(
                "4.syntax.ftl.fluent-templates",
                seen.line("fluent-templates").starts_with("panic="),
                format!(
                    "first lookup panics (static_loader! unwraps each parse in its LazyLock): {}",
                    seen.line("fluent-templates")
                ),
            );
            check(
                "4.syntax.ftl.i18n-embed",
                seen.field("i18n-embed", "en") == Some("Read more"),
                format!(
                    "loads the partial resource; the parse error only goes to log::error!: {}",
                    seen.line("i18n-embed")
                ),
            );
        }
    }

    {
        let mut edits = Edits::new();
        edits.append(BLOG_YML, "\nprobe: [unclosed\n");
        touch(RUST_I18N_BLOG_SRC);
        let b = build(Profile::Dev, &["-p", "rust-i18n-blog"]);
        check(
            "4.syntax.yaml.compile-error",
            !b.ok && b.stderr.contains("Invalid YAML format"),
            format!("en.yml ends with `probe: [unclosed`: {:?}", b.error_line("Invalid YAML format")),
        );
    }
    check("4.syntax.yaml.restored", build(Profile::Dev, &["-p", "rust-i18n-blog"]).ok, "file restored, rust-i18n-blog compiles again");
}

// ---------------------------------------------------------------------------
// rebuild: is a locale file change picked up by `cargo build`?
// ---------------------------------------------------------------------------

/// What one step should do to one library: recompile its blog crate, and
/// show the change in `subject`'s output.
struct Expect {
    recompiled: bool,
    shown: bool,
    why: &'static str,
}

const fn expect(recompiled: bool, shown: bool, why: &'static str) -> Expect {
    Expect { recompiled, shown, why }
}

fn edit_expectations(profile: Profile) -> [Expect; 5] {
    [
        expect(true, true, "include_str! puts the file in rustc's dep-info"),
        expect(true, true, "static_loader! emits one include_str! per file"),
        if profile == Profile::Release {
            expect(true, true, "rust-embed emits one include_bytes! per file without debug_assertions")
        } else {
            expect(false, true, "with debug_assertions rust-embed reads the folder at runtime; fl! does not track the file")
        },
        expect(false, false, "STALE: i18n! reads the YAML in the proc macro and emits no include_*, so cargo never learns of it"),
        expect(true, true, "the build script's rerun-if-changed on the directory reruns it, which recompiles the crate"),
    ]
}

fn new_locale_expectations(profile: Profile) -> [Expect; 5] {
    [
        expect(false, false, "the file list is code in feature-blog; adding a locale is a code change, which recompiles"),
        expect(false, false, "STALE: the directory is listed when the macro expands; cargo does not track directories"),
        if profile == Profile::Release {
            expect(false, false, "STALE: the folder is listed when the derive expands; cargo does not track directories")
        } else {
            expect(false, true, "rust-embed lists the folder at runtime")
        },
        expect(false, false, "STALE: i18n! globs the directory in the proc macro"),
        expect(true, true, "rerun-if-changed on a directory also sees new files"),
    ]
}

fn forced_expectations() -> [Expect; 5] {
    [
        expect(true, false, "the edited text is shown; fr is not, because the file list is code"),
        expect(true, true, "recompiling re-lists the directory"),
        expect(true, true, "recompiling re-lists the folder"),
        expect(true, true, "recompiling re-reads the YAML"),
        expect(true, true, "recompiling re-reads the YAML"),
    ]
}

/// One line per library: whether its blog crate was recompiled and whether
/// `what` is visible in `subject`'s output, against the expectation.
fn report_step(
    p: &str,
    step: &str,
    what: &str,
    b: &Build,
    seen: &Seen,
    expected: &[Expect; 5],
    shown: impl Fn(&str) -> bool,
) {
    for ((lib, krate, _), want) in LIBS.iter().zip(expected) {
        let recompiled = b.recompiled(krate);
        let is_shown = shown(lib);
        check(
            &format!("4.rebuild.{p}.{step}.{lib}"),
            b.ok && recompiled == want.recompiled && is_shown == want.shown,
            format!(
                "{krate} recompiled: {}; {what} visible: {} ({}) [{}]",
                yes(recompiled),
                yes(is_shown),
                want.why,
                seen.line(lib)
            ),
        );
    }
}

fn rebuild() {
    for profile in [Profile::Dev, Profile::Release] {
        let p = profile.name();
        let subject = ["-p", "subject"];
        let first = build(profile, &subject);
        if !first.ok {
            check(&format!("4.rebuild.{p}.build"), false, first.error_line("error"));
            continue;
        }
        let settled = build(profile, &subject);
        let seen = run_subject(&settled);
        let pristine = LIBS.iter().all(|(lib, ..)| {
            seen.field(lib, "en") == Some("Read more")
                && seen.field(lib, "fr") == Some("Read more")
                && seen.field(lib, "locales") == Some("de,en")
        });
        check(
            &format!("4.rebuild.{p}.baseline"),
            settled.ok && settled.all_fresh() && pristine,
            format!(
                "a second build without changes: {} artifacts, all fresh; every library prints en=\"Read more\", \
                 fr falling back to en, locales de,en",
                settled.artifacts.len()
            ),
        );

        let mut edits = Edits::new();
        edits.replace(BLOG_FTL, "blog-read-more = Read more", "blog-read-more = Read more (edited)");
        edits.replace(BLOG_YML, "read_more: Read more", "read_more: Read more (edited)");
        let b = build(profile, &subject);
        let seen = run_subject(&b);
        let edited = |lib: &str| seen.field(lib, "en") == Some("Read more (edited)");
        report_step(p, "edit-message", "edited text", &b, &seen, &edit_expectations(profile), edited);

        edits.create(FR_FTL, "blog-read-more = Lire la suite\n");
        edits.create(FR_YML, "blog:\n  read_more: Lire la suite\n");
        let b = build(profile, &subject);
        let seen = run_subject(&b);
        let has_fr = |lib: &str| {
            seen.field(lib, "fr") == Some("Lire la suite") && seen.field(lib, "locales").is_some_and(|l| l.split(',').any(|x| x == "fr"))
        };
        report_step(p, "new-locale-file", "fr", &b, &seen, &new_locale_expectations(profile), has_fr);

        for (_, _, src) in LIBS {
            touch(src);
        }
        let b = build(profile, &subject);
        let seen = run_subject(&b);
        let both = |lib: &str| seen.field(lib, "en") == Some("Read more (edited)") && seen.field(lib, "fr") == Some("Lire la suite");
        report_step(p, "after-touching-src", "edited text and fr", &b, &seen, &forced_expectations(), both);

        edits.restore();
    }
}

// ---------------------------------------------------------------------------
// size: release binary size per library.
// ---------------------------------------------------------------------------

const SIZE_BINS: [(&str, &str); 6] = [
    ("baseline", "size-baseline"),
    ("fluent-bundle", "size-fluent-bundle"),
    ("catalogue", "size-catalogue"),
    ("fluent-templates", "size-fluent-templates"),
    ("i18n-embed", "size-i18n-embed"),
    ("rust-i18n", "size-rust-i18n"),
];

fn kib(bytes: u64) -> f64 {
    bytes as f64 / 1024.0
}

/// Code bytes per crate from an MSVC link map (`/MAP`): the symbols of
/// section 0001 (`.text*`) sorted by offset, each sized up to the next symbol,
/// grouped by the library the object came from (`libfoo-<hash>:...` -> `foo`;
/// the binary's own objects -> its crate name). Generic code counts in the
/// crate that instantiated it. Returns the section size and the groups,
/// largest first.
fn text_by_crate(map: &str) -> (u64, Vec<(String, u64)>) {
    let mut end = 0;
    let mut symbols: Vec<(u64, String)> = Vec::new();
    for line in map.lines() {
        let fields: Vec<&str> = line.split_whitespace().collect();
        let Some((section, offset)) = fields.first().and_then(|a| a.split_once(':')) else { continue };
        let Ok(offset) = u64::from_str_radix(offset, 16) else { continue };
        if section != "0001" || fields.len() < 3 {
            continue;
        }
        // Section table: `0001:00000000 000496e0H .text CODE`.
        if let Some(len) = fields[1].strip_suffix('H').and_then(|l| u64::from_str_radix(l, 16).ok()) {
            end = end.max(offset + len);
            continue;
        }
        // Symbol: `0001:0001ab30 <name> <rva+base> f <lib>:<object>`.
        let object = fields[fields.len() - 1];
        let krate = match object.split_once(':') {
            Some((lib, _)) => {
                let lib = lib.strip_prefix("lib").unwrap_or(lib);
                lib.rsplit_once('-').map_or(lib, |(name, hash)| if hash.len() == 16 { name } else { lib })
            }
            None => object.split('.').next().unwrap_or(object),
        };
        symbols.push((offset, krate.to_owned()));
    }
    symbols.sort();
    let mut by_crate: BTreeMap<String, u64> = BTreeMap::new();
    for (i, (offset, krate)) in symbols.iter().enumerate() {
        let next = symbols[i + 1..].iter().map(|s| s.0).find(|&o| o > *offset).unwrap_or(end);
        *by_crate.entry(krate.clone()).or_default() += next.saturating_sub(*offset);
    }
    let mut groups: Vec<(String, u64)> = by_crate.into_iter().collect();
    groups.sort_by_key(|g| std::cmp::Reverse(g.1));
    (end, groups)
}

/// Relinks each release size binary with `/MAP` and reports where its code
/// comes from.
fn text_attribution() {
    if !cfg!(target_env = "msvc") {
        result("5.size.release.text", "skipped: needs an MSVC link map");
        return;
    }
    let maps = root().join("target").join("probe-maps");
    fs::create_dir_all(&maps).expect("create map dir");
    for (lib, bin) in SIZE_BINS {
        let map = maps.join(format!("{bin}.map"));
        let out = cargo()
            .args(["rustc", "--release", "-p", "cost", "--bin", bin, "--color=never", "--"])
            .arg(format!("-Clink-arg=/MAP:{}", map.display()))
            .output()
            .expect("cargo runs");
        let text = fs::read_to_string(&map).unwrap_or_default();
        if !out.status.success() || text.is_empty() {
            check(&format!("5.size.release.text.{lib}"), false, "no link map produced");
            continue;
        }
        let (total, groups) = text_by_crate(&text);
        let top: Vec<String> =
            groups.iter().take(8).map(|(krate, bytes)| format!("{krate} {:.0}", kib(*bytes))).collect();
        result(
            &format!("5.size.release.text.{lib}"),
            format!("code {:.0} KiB, by crate (KiB): {}", kib(total), top.join(", ")),
        );
    }
}

fn size() {
    for profile in [Profile::Release, Profile::ReleaseLto] {
        let p = profile.name();
        let b = build(profile, &["-p", "cost", "--bins"]);
        if !b.ok {
            check(&format!("5.size.{p}.build"), false, b.error_line("error"));
            continue;
        }
        let mut baseline = 0;
        let mut outputs = Vec::new();
        for (lib, bin) in SIZE_BINS {
            let exe = b.exe(bin);
            let bytes = fs::metadata(exe).map(|m| m.len()).expect("executable exists");
            let out = Command::new(exe).output().expect("size binary runs");
            let text = String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n");
            if !out.status.success() || text != "3 comments\nRead more\n" {
                outputs.push(format!("{bin}: {text:?}"));
            }
            if lib == "baseline" {
                baseline = bytes;
            }
            result(
                &format!("5.size.{p}.{lib}"),
                format!("{bytes} bytes = {:.0} KiB ({:+.0} KiB over baseline)", kib(bytes), kib(bytes) - kib(baseline)),
            );
        }
        check(
            &format!("5.size.{p}.outputs"),
            outputs.is_empty(),
            format!("every size binary prints \"3 comments\" and \"Read more\"; wrong: {outputs:?}"),
        );
        // Fat LTO merges every crate into one object, so only the release
        // link map can say which crate the code came from.
        if profile == Profile::Release {
            text_attribution();
        }
    }
}

fn main() {
    let mode = std::env::args().nth(1).unwrap_or_default();
    let run: &[fn()] = match mode.as_str() {
        "fail" => &[fail],
        "rebuild" => &[rebuild],
        "size" => &[size],
        "all" => &[fail, rebuild, size],
        _ => {
            eprintln!("usage: cargo +stable run -p probe -- fail|rebuild|size|all");
            std::process::exit(2);
        }
    };
    let recovered = Edits::recover();
    if recovered > 0 {
        result("probe.recovered", format!("undid {recovered} file change(s) left by an interrupted run"));
    }
    let version = cargo().arg("--version").output().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned());
    result(
        "probe.toolchain",
        format!(
            "{} (RUSTUP_TOOLCHAIN={})",
            version.unwrap_or_else(|e| format!("<{e}>")),
            std::env::var("RUSTUP_TOOLCHAIN").unwrap_or_default()
        ),
    );
    for f in run {
        f();
    }
    let failures = FAILURES.with(Cell::get);
    println!("SUMMARY: {failures} failure(s)");
    if failures > 0 {
        std::process::exit(1);
    }
}
