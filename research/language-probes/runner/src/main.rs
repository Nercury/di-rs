//! # language-probes
//!
//! Settles, by compiling real code, which Rust language features a dependency-injection library
//! can rely on with the stable toolchain (1.100.0 when written) and which still need nightly
//! (1.102.0-nightly, 2026-11-19), including the feature gate each one needs.
//!
//! Every file in `../probes/` is a tiny single-file crate that demonstrates one claim (stated in
//! its `//!` header). This runner compiles each probe up to three times and compares the outcome
//! with the expectations written in the probe header:
//!
//! - `stable`: the stable `rustc --edition 2024`;
//! - `nightly`: the nightly `rustc --edition 2024` without any gate (shows whether a feature has
//!   been stabilized on nightly since 1.100);
//! - `nightly+gate`: nightly with `--cfg nightly_probe`, only for probes that contain
//!   `#![cfg_attr(nightly_probe, feature(...))]`; this names the gate that is needed. When a gate
//!   has meanwhile been stabilized, nightly says so ("has been stable since 1.101.0").
//!
//! A probe can add variants with extra compiler flags by naming them in its header:
//! `//@ nightly[-Zpolonius=off]: ...` compiles with nightly plus `-Zpolonius=off` (several
//! flags are separated by spaces; a flag cannot contain `:`). These variants compare one
//! compiler with and without a setting, e.g. the Polonius borrow checker or the trait solver.
//!
//! This nightly enables `-Znext-solver=globally` by default for testing (rustc reports it when a
//! crate opts out, see `k_generic_const_exprs`), so nightly results come from the
//! next-generation trait solver; `nightly[-Znext-solver=coherence]` gives the old solver on the
//! same compiler.
//!
//! Probes that need crates.io dependencies are binaries of fixture packages:
//! `../fixtures/<package>/src/bin/<probe>.rs`, where the directory name is the package name and
//! its `Cargo.toml` pins the dependencies (one package per dependency configuration, e.g. froodi
//! with default features and with `async`). Their headers use the same format. The runner
//! builds each one with the toolchain's own cargo, `cargo rustc --locked -p <package> --bin
//! <probe> -- <flags>`, so the flags reach only the probe crate, in a target directory per
//! variant (`target/fixture-builds/<variant>`). Fixture packages are workspace members but not
//! default members, so a plain `cargo build` never compiles the ones that must fail.
//!
//! Bin probes marked `//@ run` are executed after every successful compile. They assert their
//! own runtime claims (a failed assertion fails the probe) and print `RESULT` lines. Each probe
//! yields one `PASS`/`FAIL` line (`INCONCLUSIVE` if a toolchain it expects is not installed),
//! with the headline compiler diagnostics and `RESULT` lines indented under it. A variant that
//! runs without a stated expectation counts as `FAIL`. The full compiler output of every variant
//! is written to `target/probe-logs/<probe>.<variant>.txt`.
//!
//! ## Commands (run from the build directory, `research/language-probes`)
//!
//! - All probes: `cargo +stable run -p language-probes`
//! - Only probes whose file name contains a filter: `cargo +stable run -p language-probes -- rtn`
//!   (e.g. `-- polonius`, `-- froodi`, `-- two_failing_bounds`)
//! - Full compiler output on the console:
//!   `cargo +stable run -p language-probes -- --verbose h_missing_dep`
//! - Probes that need crates.io dependencies (trait-variant, dynosaur):
//!   `cargo +stable run -p crate-probes`
//!
//! The runner finds the compilers with `rustup which rustc|cargo --toolchain stable|nightly`, so
//! the toolchain that builds the runner itself does not matter. From a clean target directory
//! the whole suite, including froodi built once per fixture variant, takes about 20 s on 24
//! cores (crates already downloaded).
//!
//! ## Probe header format
//!
//! ```text
//! //! Claim that the probe demonstrates (first paragraph is printed by the runner).
//! //@ type: lib | bin                  (fixture probes are always bin)
//! //@ run                              (bin only: execute after compiling)
//! //@ stable: ok | error | error[E0658] ["text that must appear"]... [!"text that must not"]...
//! //@ nightly: ...
//! //@ nightly+gate: ...
//! //@ nightly[-Zflag -Zother]: ...     (extra variant with these compiler flags)
//! ```
//!
//! `ok`/`error` is the compile outcome, `error[EXXXX]` also requires that error code, quoted
//! strings must appear in the compiler output or in the probe's run output, and quoted strings
//! after `!` must appear in neither. Probes are compiled with `-A unused` so that only meaningful
//! warnings remain; paths into the toolchain's own sources are shown as `$SYSROOT`, into the
//! cargo registry as `$CARGO_REGISTRY` and into this build directory as `$BUILD`.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::{env, fs, io, thread};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Toolchain {
    Stable,
    Nightly,
}

impl Toolchain {
    fn name(self) -> &'static str {
        match self {
            Toolchain::Stable => "stable",
            Toolchain::Nightly => "nightly",
        }
    }
}

/// One way of compiling a probe: a toolchain, optionally with the probe's feature gates
/// (`--cfg nightly_probe`) and extra compiler flags.
#[derive(Clone)]
struct Variant {
    label: String,
    toolchain: Toolchain,
    gated: bool,
    flags: Vec<String>,
}

/// The variants every probe gets; `nightly+gate` only when the probe declares gates.
const STANDARD_VARIANTS: [&str; 3] = ["stable", "nightly", "nightly+gate"];

impl Variant {
    /// Parses `stable`, `nightly` or `nightly+gate`, optionally followed by `[flags]`.
    fn parse(label: &str) -> Result<Variant, String> {
        let (base, flags) = match label.split_once('[') {
            Some((base, rest)) => {
                let inner = rest.strip_suffix(']').ok_or_else(|| format!("missing `]` in `{label}`"))?;
                (base, inner.split_whitespace().map(String::from).collect())
            }
            None => (label, Vec::new()),
        };
        let (toolchain, gated) = match base {
            "stable" => (Toolchain::Stable, false),
            "nightly" => (Toolchain::Nightly, false),
            "nightly+gate" => (Toolchain::Nightly, true),
            other => return Err(format!("unknown directive `{other}`")),
        };
        Ok(Variant { label: label.to_string(), toolchain, gated, flags })
    }

    /// The label as a file-name component (`nightly+gate` -> `nightly-gate`).
    fn file_label(&self) -> String {
        self.label
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() || "-_=.".contains(c) { c } else { '-' })
            .collect()
    }
}

/// A located toolchain: its own `rustc` and `cargo` binaries and its sysroot.
struct Compiler {
    rustc: PathBuf,
    cargo: PathBuf,
    sysroot: String,
    version: String,
}

/// Expected outcome of one variant, parsed from a `//@ <variant>: ...` line.
struct Expectation {
    compiles: bool,
    codes: Vec<String>,
    needles: Vec<String>,
    absent: Vec<String>,
}

enum Source {
    /// `probes/<name>.rs`, compiled with the toolchain's `rustc`.
    File,
    /// `fixtures/<package>/src/bin/<name>.rs`, built with the toolchain's `cargo`.
    Fixture { package: String },
}

struct Probe {
    name: String,
    /// Path relative to the build directory, for logs.
    display_path: String,
    file_name: String,
    source: Source,
    claim: String,
    is_bin: bool,
    run: bool,
    gates: Vec<String>,
    expectations: Vec<(String, Expectation)>,
}

impl Probe {
    /// The standard variants that apply plus every flagged variant the header names.
    fn variants(&self) -> Vec<Variant> {
        let mut variants: Vec<Variant> = STANDARD_VARIANTS
            .iter()
            .map(|label| Variant::parse(label).expect("standard variant"))
            .filter(|variant| !variant.gated || !self.gates.is_empty())
            .collect();
        for (label, _) in &self.expectations {
            if label.contains('[') {
                variants.push(Variant::parse(label).expect("validated when the header was parsed"));
            }
        }
        variants
    }
}

struct RunOutput {
    success: bool,
    stdout: String,
    stderr: String,
}

struct Outcome {
    variant: Variant,
    compiled: bool,
    diagnostics: String,
    run: Option<RunOutput>,
}

/// Directories and paths shared by every compile.
struct Layout {
    root: PathBuf,
    probes_dir: PathBuf,
    target_dir: PathBuf,
    /// `<cargo home>/registry/src`, shortened to `$CARGO_REGISTRY` in diagnostics.
    registry_src: Option<String>,
}

fn main() {
    let mut verbose = false;
    let mut filters = Vec::new();
    for arg in env::args().skip(1) {
        match arg.as_str() {
            "--verbose" | "-v" => verbose = true,
            _ => filters.push(arg),
        }
    }

    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().expect("runner lives in the build dir");
    let layout = Layout {
        root: root.to_path_buf(),
        probes_dir: root.join("probes"),
        target_dir: root.join("target"),
        registry_src: cargo_home().map(|home| home.join("registry").join("src").to_string_lossy().into_owned()),
    };
    let logs_dir = layout.target_dir.join("probe-logs");
    fs::create_dir_all(&logs_dir).expect("create log dir");

    let stable = locate_compiler(Toolchain::Stable);
    let nightly = locate_compiler(Toolchain::Nightly);
    for (toolchain, compiler) in [(Toolchain::Stable, &stable), (Toolchain::Nightly, &nightly)] {
        match compiler {
            Ok(c) => println!("TOOLCHAIN {:<7} {}", toolchain.name(), c.version),
            Err(e) => println!("INCONCLUSIVE toolchain {} unavailable: {e}", toolchain.name()),
        }
    }

    let mut probes = discover(&layout).unwrap_or_else(|e| panic!("bad probe: {e}"));
    probes.retain(|probe| filters.is_empty() || filters.iter().any(|f| probe.name.contains(f.as_str())));
    probes.sort_by(|a, b| a.name.cmp(&b.name));
    for pair in probes.windows(2) {
        assert!(pair[0].name != pair[1].name, "two probes are named {}", pair[0].name);
    }

    // Every (probe, variant) pair is an independent compiler invocation; run them on all cores.
    // Fixture builds come first: their dependency builds are the slowest jobs.
    let mut jobs: Vec<(usize, Variant)> = probes
        .iter()
        .enumerate()
        .flat_map(|(index, probe)| probe.variants().into_iter().map(move |variant| (index, variant)))
        .collect();
    jobs.sort_by_key(|(index, _)| matches!(probes[*index].source, Source::File));
    let outcomes: Mutex<Vec<Option<Outcome>>> = Mutex::new((0..jobs.len()).map(|_| None).collect());
    let next_job = AtomicUsize::new(0);
    let workers = thread::available_parallelism().map_or(4, |n| n.get());
    thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                loop {
                    let job = next_job.fetch_add(1, Ordering::Relaxed);
                    let Some((index, variant)) = jobs.get(job) else { break };
                    let compiler = match variant.toolchain {
                        Toolchain::Stable => &stable,
                        Toolchain::Nightly => &nightly,
                    };
                    let Ok(compiler) = compiler else { continue };
                    let outcome = compile(&probes[*index], variant, compiler, &layout);
                    outcomes.lock().unwrap()[job] = Some(outcome);
                }
            });
        }
    });
    let outcomes = outcomes.into_inner().unwrap();

    let (mut passed, mut failed, mut inconclusive) = (0, 0, 0);
    for (index, probe) in probes.iter().enumerate() {
        // Outcomes in the probe's own variant order, whatever order the jobs ran in.
        let probe_outcomes: Vec<&Outcome> = probe
            .variants()
            .iter()
            .filter_map(|variant| {
                jobs.iter()
                    .zip(&outcomes)
                    .find(|((i, v), _)| *i == index && v.label == variant.label)
                    .and_then(|(_, outcome)| outcome.as_ref())
            })
            .collect();
        for outcome in &probe_outcomes {
            write_log(&logs_dir, probe, outcome);
        }
        match report(probe, &probe_outcomes, verbose) {
            Verdict::Pass => passed += 1,
            Verdict::Fail => failed += 1,
            Verdict::Inconclusive => inconclusive += 1,
        }
    }
    println!(
        "SUMMARY {} probes: {passed} PASS, {failed} FAIL, {inconclusive} INCONCLUSIVE (full output in {})",
        probes.len(),
        logs_dir.display()
    );
    if failed > 0 || inconclusive > 0 {
        std::process::exit(1);
    }
}

fn cargo_home() -> Option<PathBuf> {
    env::var_os("CARGO_HOME")
        .map(PathBuf::from)
        .or_else(|| env::var_os("USERPROFILE").or_else(|| env::var_os("HOME")).map(|home| PathBuf::from(home).join(".cargo")))
}

fn locate_compiler(toolchain: Toolchain) -> Result<Compiler, String> {
    let which = |tool: &str| -> Result<PathBuf, String> {
        let output = Command::new("rustup")
            .args(["which", tool, "--toolchain", toolchain.name()])
            .output()
            .map_err(|e| format!("cannot run rustup: {e}"))?;
        if !output.status.success() {
            return Err(String::from_utf8_lossy(&output.stderr).trim().to_string());
        }
        Ok(PathBuf::from(String::from_utf8_lossy(&output.stdout).trim()))
    };
    let rustc = which("rustc")?;
    let cargo = which("cargo")?;
    let query = |arg: &[&str]| -> Result<String, String> {
        let output = Command::new(&rustc).args(arg).output().map_err(|e| e.to_string())?;
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
    };
    Ok(Compiler { version: query(&["-V"])?, sysroot: query(&["--print", "sysroot"])?, rustc, cargo })
}

/// Collects `probes/*.rs` and `fixtures/<package>/src/bin/*.rs`.
fn discover(layout: &Layout) -> Result<Vec<Probe>, String> {
    let rust_files = |dir: &Path| -> io::Result<Vec<PathBuf>> {
        let mut files = Vec::new();
        for entry in fs::read_dir(dir)? {
            let path = entry?.path();
            if path.extension().is_some_and(|ext| ext == "rs") {
                files.push(path);
            }
        }
        Ok(files)
    };
    let mut probes = Vec::new();
    for path in rust_files(&layout.probes_dir).map_err(|e| format!("read probes dir: {e}"))? {
        probes.push(parse_probe(&path, Source::File, &layout.root)?);
    }
    let fixtures_dir = layout.root.join("fixtures");
    if fixtures_dir.is_dir() {
        for entry in fs::read_dir(&fixtures_dir).map_err(|e| format!("read fixtures dir: {e}"))? {
            let package_dir = entry.map_err(|e| e.to_string())?.path();
            let bin_dir = package_dir.join("src").join("bin");
            if !bin_dir.is_dir() {
                continue;
            }
            let package = package_dir.file_name().unwrap().to_string_lossy().into_owned();
            for path in rust_files(&bin_dir).map_err(|e| format!("read {}: {e}", bin_dir.display()))? {
                probes.push(parse_probe(&path, Source::Fixture { package: package.clone() }, &layout.root)?);
            }
        }
    }
    Ok(probes)
}

fn parse_probe(path: &Path, source: Source, root: &Path) -> Result<Probe, String> {
    let text = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let name = path.file_stem().unwrap().to_string_lossy().into_owned();
    let mut probe = Probe {
        display_path: path.strip_prefix(root).unwrap_or(path).to_string_lossy().replace('\\', "/"),
        file_name: path.file_name().unwrap().to_string_lossy().into_owned(),
        is_bin: matches!(source, Source::Fixture { .. }),
        source,
        claim: String::new(),
        run: false,
        gates: Vec::new(),
        expectations: Vec::new(),
        name,
    };
    let mut claim_lines = Vec::new();
    let mut claim_done = false;
    for line in text.lines().map(str::trim) {
        if let Some(doc) = line.strip_prefix("//!") {
            if doc.trim().is_empty() {
                claim_done = true;
            } else if !claim_done {
                claim_lines.push(doc.trim());
            }
        } else if let Some(directive) = line.strip_prefix("//@") {
            let (key, value) = directive.split_once(':').unwrap_or((directive, ""));
            match key.trim() {
                "type" => probe.is_bin |= value.trim() == "bin",
                "run" => probe.run = true,
                label => {
                    Variant::parse(label).map_err(|e| format!("{}: {e}", probe.name))?;
                    let expectation = parse_expectation(value).map_err(|e| format!("{}: {e}", probe.name))?;
                    probe.expectations.push((label.to_string(), expectation));
                }
            }
        }
    }
    probe.claim = claim_lines.join(" ");
    const GATE_MARKER: &str = "cfg_attr(nightly_probe, feature(";
    if let Some(start) = text.find(GATE_MARKER) {
        let rest = &text[start + GATE_MARKER.len()..];
        let list = &rest[..rest.find(')').unwrap_or(rest.len())];
        probe.gates = list.split(',').map(str::trim).filter(|s| !s.is_empty()).map(String::from).collect();
    }
    Ok(probe)
}

fn parse_expectation(spec: &str) -> Result<Expectation, String> {
    let mut expectation = Expectation { compiles: true, codes: Vec::new(), needles: Vec::new(), absent: Vec::new() };
    let mut saw_outcome = false;
    let mut rest = spec.trim();
    while !rest.is_empty() {
        let (negated, after) = match rest.strip_prefix("!\"") {
            Some(after) => (true, Some(after)),
            None => (false, rest.strip_prefix('"')),
        };
        if let Some(quoted) = after {
            let end = quoted.find('"').ok_or("unterminated quote in expectation")?;
            let list = if negated { &mut expectation.absent } else { &mut expectation.needles };
            list.push(quoted[..end].to_string());
            rest = quoted[end + 1..].trim_start();
            continue;
        }
        let end = rest.find(char::is_whitespace).unwrap_or(rest.len());
        let token = &rest[..end];
        rest = rest[end..].trim_start();
        match token {
            "ok" => expectation.compiles = true,
            "error" => expectation.compiles = false,
            code if code.starts_with("error[") && code.ends_with(']') => {
                expectation.compiles = false;
                expectation.codes.push(code["error[".len()..code.len() - 1].to_string());
            }
            other => return Err(format!("unknown expectation token `{other}`")),
        }
        saw_outcome = true;
    }
    if !saw_outcome {
        return Err("expectation needs `ok` or `error`".to_string());
    }
    Ok(expectation)
}

fn compile(probe: &Probe, variant: &Variant, compiler: &Compiler, layout: &Layout) -> Outcome {
    let exe_name = format!("{}{}", probe.name, env::consts::EXE_SUFFIX);
    let (output, exe) = match &probe.source {
        Source::File => {
            let out_dir = layout.target_dir.join("probe-builds").join(variant.file_label()).join(&probe.name);
            fs::create_dir_all(&out_dir).expect("create build dir");
            let mut command = Command::new(&compiler.rustc);
            command
                .current_dir(&layout.probes_dir)
                .arg("--edition=2024")
                .arg(if probe.is_bin { "--crate-type=bin" } else { "--crate-type=lib" })
                .arg(format!("--crate-name={}", probe.name))
                .arg("--out-dir")
                .arg(&out_dir)
                .arg("--check-cfg=cfg(nightly_probe)")
                .arg("-Aunused")
                .arg("--color=never")
                .arg("--diagnostic-width=120")
                .arg(&probe.file_name);
            if variant.gated {
                command.arg("--cfg=nightly_probe");
            }
            command.args(&variant.flags);
            (command.output(), out_dir.join(&exe_name))
        }
        Source::Fixture { package } => {
            // The toolchain's own cargo with its own rustc; `--locked` keeps Cargo.lock as the
            // outer build resolved it. Flags after `--` apply to the probe crate only.
            let target_dir = layout.target_dir.join("fixture-builds").join(variant.file_label());
            let mut command = Command::new(&compiler.cargo);
            command
                .current_dir(&layout.root)
                .env("RUSTC", &compiler.rustc)
                .env("RUSTUP_TOOLCHAIN", variant.toolchain.name())
                .env_remove("RUSTFLAGS")
                .env_remove("CARGO_ENCODED_RUSTFLAGS")
                .env_remove("RUSTC_WRAPPER")
                .env_remove("RUSTC_WORKSPACE_WRAPPER")
                .env_remove("CARGO_TARGET_DIR")
                .env_remove("CARGO_BUILD_TARGET_DIR")
                .args(["rustc", "--locked", "--color=never", "--package", package, "--bin", &probe.name])
                .arg("--target-dir")
                .arg(&target_dir)
                .args(["--", "-Aunused", "--diagnostic-width=120", "--check-cfg=cfg(nightly_probe)"]);
            if variant.gated {
                command.arg("--cfg=nightly_probe");
            }
            command.args(&variant.flags);
            (command.output(), target_dir.join("debug").join(&exe_name))
        }
    };
    let output: Output = output.unwrap_or_else(|e| panic!("cannot start the compiler for {}: {e}", probe.name));
    let mut diagnostics = clean_paths(&String::from_utf8_lossy(&output.stderr), &compiler.sysroot, layout);
    if matches!(probe.source, Source::Fixture { .. }) {
        diagnostics = strip_cargo_status(&diagnostics);
    }
    let compiled = output.status.success();
    let run = (compiled && probe.run).then(|| match Command::new(&exe).output() {
        Ok(o) => RunOutput {
            success: o.status.success(),
            stdout: String::from_utf8_lossy(&o.stdout).replace("\r\n", "\n"),
            stderr: String::from_utf8_lossy(&o.stderr).replace("\r\n", "\n"),
        },
        Err(e) => RunOutput { success: false, stdout: String::new(), stderr: format!("cannot start: {e}") },
    });
    Outcome { variant: variant.clone(), compiled, diagnostics, run }
}

/// Normalizes line endings and shortens paths into the toolchain's sysroot (where `rust-src`
/// lives), the cargo registry and this build directory, so diagnostics stay short and
/// comparable.
fn clean_paths(text: &str, sysroot: &str, layout: &Layout) -> String {
    let mut text = text.replace("\r\n", "\n");
    let root = layout.root.to_string_lossy();
    let prefixes = [(sysroot, "$SYSROOT"), (layout.registry_src.as_deref().unwrap_or(""), "$CARGO_REGISTRY"), (&*root, "$BUILD")];
    for (prefix, replacement) in prefixes {
        if !prefix.is_empty() {
            text = text.replace(prefix, replacement).replace(&prefix.replace('\\', "/"), replacement);
        }
    }
    text
}

/// Drops cargo's progress lines (`   Compiling froodi ...`, `    Blocking waiting ...`), which
/// depend on what was already built; rustc's diagnostics never start with them.
fn strip_cargo_status(text: &str) -> String {
    const STATUS: [&str; 10] =
        ["Compiling ", "Finished ", "Blocking ", "Downloading ", "Downloaded ", "Updating ", "Locking ", "Adding ", "Checking ", "Fresh "];
    text.lines()
        .filter(|line| !(line.starts_with(' ') && STATUS.iter().any(|status| line.trim_start().starts_with(status))))
        .map(|line| format!("{line}\n"))
        .collect()
}

/// Returns the problems found for one variant, or `None` if the probe states no expectation for it.
fn judge(probe: &Probe, outcome: &Outcome) -> Option<Vec<String>> {
    let label = outcome.variant.label.as_str();
    let (_, expectation) = probe.expectations.iter().find(|(expected, _)| expected == label)?;
    let mut problems = Vec::new();
    if outcome.compiled != expectation.compiles {
        let (want, got) = if expectation.compiles { ("ok", "error") } else { ("error", "ok") };
        problems.push(format!("{label}: expected {want}, got {got}"));
    }
    for code in &expectation.codes {
        if !outcome.diagnostics.contains(&format!("error[{code}]")) {
            problems.push(format!("{label}: expected error code {code}"));
        }
    }
    let run_stdout = outcome.run.as_ref().map_or("", |run| run.stdout.as_str());
    let found = |needle: &str| outcome.diagnostics.contains(needle) || run_stdout.contains(needle);
    for needle in &expectation.needles {
        if !found(needle) {
            problems.push(format!("{label}: expected output to contain {needle:?}"));
        }
    }
    for needle in &expectation.absent {
        if found(needle) {
            problems.push(format!("{label}: expected output not to contain {needle:?}"));
        }
    }
    if let Some(run) = &outcome.run
        && !run.success
    {
        problems.push(format!("{label}: probe binary failed: {}", run.stderr.trim()));
    }
    Some(problems)
}

/// Distinct top-level `error...`/`warning...` lines (repeats counted), without summary lines
/// from rustc (`aborting due to`, `N warnings emitted`) or cargo (`could not compile`,
/// `generated N warnings`).
fn headlines(diagnostics: &str) -> Vec<String> {
    let mut distinct: Vec<(&str, usize)> = Vec::new();
    let lines = diagnostics.lines().filter(|line| {
        (line.starts_with("error") || line.starts_with("warning"))
            && !line.starts_with("error: aborting due to")
            && !line.starts_with("error: could not compile")
            && !(line.starts_with("warning:") && (line.contains("emitted") || line.contains("generated")))
    });
    for line in lines {
        match distinct.iter_mut().find(|(seen, _)| *seen == line) {
            Some((_, count)) => *count += 1,
            None => distinct.push((line, 1)),
        }
    }
    distinct
        .into_iter()
        .map(|(line, count)| if count > 1 { format!("{line} (x{count})") } else { line.to_string() })
        .collect()
}

fn summary(outcome: &Outcome) -> String {
    if outcome.compiled {
        return match &outcome.run {
            Some(run) if !run.success => "ok, run failed".to_string(),
            _ => "ok".to_string(),
        };
    }
    let mut codes: Vec<&str> = outcome
        .diagnostics
        .match_indices("error[E")
        .map(|(start, _)| &outcome.diagnostics[start..start + "error[E0000]".len()])
        .collect();
    codes.sort();
    codes.dedup();
    if codes.is_empty() { "error".to_string() } else { codes.join(" ") }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Verdict {
    Pass,
    Fail,
    /// An expected variant did not run because its toolchain is unavailable.
    Inconclusive,
}

/// Prints the probe's PASS/FAIL/INCONCLUSIVE line and details.
fn report(probe: &Probe, outcomes: &[&Outcome], verbose: bool) -> Verdict {
    let mut problems = Vec::new();
    let mut unchecked = Vec::new();
    for outcome in outcomes {
        match judge(probe, outcome) {
            Some(found) => problems.extend(found),
            None => unchecked.push(outcome.variant.label.as_str()),
        }
    }
    let missing: Vec<&str> = probe
        .expectations
        .iter()
        .map(|(label, _)| label.as_str())
        .filter(|label| !outcomes.iter().any(|outcome| outcome.variant.label == *label))
        .collect();
    // A variant without an expectation is a failure too: every result must be a stated claim.
    let verdict = if !problems.is_empty() || !unchecked.is_empty() {
        Verdict::Fail
    } else if !missing.is_empty() || outcomes.is_empty() {
        Verdict::Inconclusive
    } else {
        Verdict::Pass
    };
    let verdict_label = match verdict {
        Verdict::Pass => "PASS",
        Verdict::Fail => "FAIL",
        Verdict::Inconclusive => "INCONCLUSIVE",
    };
    let columns: Vec<String> = outcomes
        .iter()
        .map(|outcome| {
            let label = if outcome.variant.gated {
                format!("nightly+gate({})", probe.gates.join(","))
            } else {
                outcome.variant.label.clone()
            };
            format!("{label}: {}", summary(outcome))
        })
        .collect();
    println!("{verdict_label} {} | {}", probe.name, columns.join(" | "));
    println!("     claim: {}", probe.claim);
    for outcome in outcomes {
        let lines = headlines(&outcome.diagnostics);
        let shown = if verbose { lines.len() } else { lines.len().min(4) };
        for line in &lines[..shown] {
            println!("     {:<12} {line}", outcome.variant.label);
        }
        if lines.len() > shown {
            println!("     {:<12} ... {} more diagnostics in the log", outcome.variant.label, lines.len() - shown);
        }
        if verbose && !outcome.diagnostics.trim().is_empty() {
            println!("----- {} full compiler output -----\n{}-----", outcome.variant.label, outcome.diagnostics);
        }
    }
    // Run output is printed once from the first variant that ran, and again for any variant
    // whose output differs from it.
    let mut printed: Vec<&str> = Vec::new();
    for outcome in outcomes {
        if let Some(run) = &outcome.run
            && !printed.contains(&run.stdout.as_str())
        {
            for line in run.stdout.lines() {
                println!("     {:<12} {line}", outcome.variant.label);
            }
            printed.push(run.stdout.as_str());
        }
    }
    for problem in &problems {
        println!("     problem: {problem}");
    }
    if !unchecked.is_empty() {
        println!("     problem: no expectation for {}", unchecked.join(", "));
    }
    if !missing.is_empty() {
        println!("     not run (toolchain unavailable): {}", missing.join(", "));
    }
    verdict
}

fn write_log(logs_dir: &Path, probe: &Probe, outcome: &Outcome) {
    let mut text = format!(
        "probe: {}\nvariant: {}\ncompiled: {}\n\n--- compiler output ---\n{}",
        probe.display_path, outcome.variant.label, outcome.compiled, outcome.diagnostics
    );
    if let Some(run) = &outcome.run {
        text.push_str(&format!(
            "\n--- run (success: {}) stdout ---\n{}\n--- run stderr ---\n{}",
            run.success, run.stdout, run.stderr
        ));
    }
    let file = logs_dir.join(format!("{}.{}.txt", probe.name, outcome.variant.file_label()));
    fs::write(file, text).expect("write probe log");
}
