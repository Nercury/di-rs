//! # Registration research build (Windows MSVC)
//!
//! How can a Rust "feature" crate make its functionality appear in an app merely by being
//! added (Symfony's "register the bundle and it works"), and how can an integration between
//! two features activate only when both are present? This workspace answers that on
//! x86_64-pc-windows-msvc by compiling and running real code. This crate is the runner: each
//! subcommand builds the relevant crates with the toolchain it was started with, runs them,
//! and prints one `PASS`/`FAIL`/`RESULT` line per observation (exit code 1 on any `FAIL`).
//!
//! ## Commands
//!
//! Run from this workspace's root directory. Replace `+stable` with `+nightly` to repeat a
//! check on nightly; the runner's inner cargo invocations inherit the toolchain.
//!
//! | check | command |
//! |---|---|
//! | 1. linkme: listed vs `use _ as _` vs `extern crate` vs call, 5 profiles, tests | `cargo +stable run -p runner -- linkme` |
//! | 2. the same matrix for inventory | `cargo +stable run -p runner -- inventory` |
//! | 3. iteration order and sort keys | `cargo +stable run -p runner -- order` |
//! | 4. runtime bridge with and without feature B | `cargo +stable run -p runner -- bridge` |
//! | 5. Cargo-level activation (optional deps, `dep?/feat`) | `cargo +stable run -p runner -- cargo-features` |
//! | 6. explicit `App::add` baseline and compile-time checks | `cargo +stable run -p runner -- explicit` |
//! | 7. binary sizes, PE sections and linker warnings | `cargo +stable run -p runner -- size` |
//! | all of the above (about 90 s from a clean target dir on 24 cores) | `cargo +stable run -p runner -- all` |
//!
//! Single cells can be run by hand, e.g.
//! `cargo +stable run -p app-matrix --bin use_as --profile release-lto`,
//! `cargo +stable test -p app-matrix --profile release-cgu1 -- --nocapture`,
//! `cargo +stable test -p kernel -- --nocapture` (unit test with the dev-dependency cycle),
//! `cargo +stable tree -e features -p cb-app-weak`,
//! `cargo +stable run -p app-many-slices --release`,
//! `cargo +stable build --manifest-path compile-fail/Cargo.toml -p typed-missing-b`.
//!
//! ## Crates
//!
//! * `kernel`: the extension points: linkme slice `LINKME_ITEMS`, `inventory::collect!(Item)`,
//!   the positional slice `LINKME_POSITIONED`, a TypeId-keyed `Container` with two contracts
//!   (`Greeter`, `Audit`), auto-discovered `FEATURES`/`BRIDGES` with `boot()`, and the explicit
//!   `App` / `TypedApp`. Its unit test and doctests observe registration inside `cargo test`
//!   of the crate that owns the extension point.
//! * `feature-{a,b}-linkme`, `feature-{a,b}-inventory`: one mechanism per crate, so results
//!   cannot mask each other. All use `#![forbid(unsafe_code)]`, as do `kernel`, `feature-a`,
//!   `feature-b` and `bridge-ab`.
//! * `relay-unref` / `relay-use`: an intermediate "bundle" crate that lists feature A in
//!   Cargo.toml and does not / does name it in code.
//! * `app-matrix`: one Cargo.toml listing every feature crate; each binary in `src/bin` (and
//!   each test in `tests/`) names a different subset.
//! * `feature-a`, `feature-b`, `bridge-ab`: features that meet only through kernel contracts;
//!   `bridge-ab` depends on the kernel alone. Each offers both auto-discovery (linkme) and an
//!   explicit `Plugin` type calling the same `register` function.
//! * `app-bridge` (A+B+bridge, A+B), `app-bridge-no-b` (A+bridge, bridge only; feature-b not in
//!   the graph), `app-explicit` (explicit and typed registration).
//! * `cargo-features/*`: `cb-a` (optional dep on `cb-b`, features `b-integration` and the weak
//!   `b-extras = ["cb-b?/extras"]`), `cb-b`, `cb-facade` (optional deps on both, feature
//!   `b = ["dep:cb-b", "cb-a?/b-integration"]`) and seven `cb-app-*` packages.
//! * `many-slices` / `app-many-slices`: 64 linkme slices in one executable (PE section count).
//! * `compile-fail/`: a separate workspace of programs that must not build.
//!
//! ## What the build demonstrates (stable 1.100.0 and nightly 1.102.0, MSVC link.exe)
//!
//! * Presence (checks 1, 2): a crate listed in Cargo.toml but never named in a target's code
//!   is not passed to the linker, so its linkme elements and inventory constructors are
//!   absent. Naming it anywhere in the target (`use feature_a as _;`, `extern crate
//!   feature_a;`, a call, or through an intermediate crate that itself names it) puts its rlib
//!   on the link line, and rustc's synthetic `symbols.o` holds an undefined reference to every
//!   `#[used]` static of each linked crate, so all registrations survive in debug, release,
//!   fat LTO and codegen-units=1, in binaries, unit tests and integration tests. An
//!   intermediate crate that only lists the feature drops it. Cargo's `unused_dependencies`
//!   lint (warn by default) flags a package where no target names a dependency, and
//!   `[lints.cargo] unused_dependencies = "deny"` turns that into a build error.
//! * Test contexts: the crate that declares the extension point cannot observe feature crates
//!   in its own unit tests (dev-dependency cycle = two copies of it: linkme panics on the
//!   duplicate slice, inventory sees nothing); edition-2024 merged doctests share one binary,
//!   so one example's `use` links the feature for all of them.
//! * Order (check 3): raw order is link order. Without LTO, rustc lists sibling crates in
//!   reverse of the order the target names them; with fat LTO, upstream modules are merged
//!   sorted by object name. inventory iterates the exact reverse of linkme. A priority field
//!   plus a name tiebreak gives one deterministic order everywhere.
//! * Bridges (checks 4, 5): a bridge that depends only on shared contracts can be linked while
//!   a feature is absent and then skips itself at runtime. Cargo features cannot activate
//!   anything because two packages merely coexist in the graph; `dep?/feat` only reacts to
//!   the same package's optional dependency being enabled.
//! * Explicit registration (check 6) links what it names; a typed builder turns "bridge without
//!   its counterpart" into a compile error, at the cost of rejecting overrides and dynamic adds.
//! * Cost (check 7): 1-5 KB per mechanism, no linker warnings; every linkme slice is two PE
//!   sections, and more than 96 sections load fine.

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::time::SystemTime;

const PROFILES: [&str; 5] = ["dev", "release", "release-lto", "release-cgu1", "release-lto-cgu1"];

const MATRIX_BINS: [&str; 6] = ["deponly", "use_as", "extern_crate", "call", "relay_unref", "relay_use"];

/// (target, context, whether feature A's two items are expected in that binary)
const EXPECTED: [(&str, &str, bool); 14] = [
    ("deponly", "main", false),
    ("use_as", "main", true),
    ("extern_crate", "main", true),
    ("call", "main", true),
    ("relay_unref", "main", false),
    ("relay_use", "main", true),
    ("deponly", "unit-test", false),
    ("use_as", "unit-test", true),
    ("extern_crate", "unit-test", true),
    ("call", "unit-test", true),
    ("relay_unref", "unit-test", false),
    ("relay_use", "unit-test", true),
    ("it_deponly", "integration-test", false),
    ("it_use_as", "integration-test", true),
];

const SIZE_BINS: [&str; 6] = ["size_none", "size_linkme", "size_inventory", "deponly", "use_as", "order_ab"];

fn main() -> ExitCode {
    let check = std::env::args().nth(1).unwrap_or_else(|| "all".to_string());
    let mut runner = Runner::default();
    runner.header();
    match check.as_str() {
        "linkme" => runner.check_presence(Mechanism::Linkme),
        "inventory" => runner.check_presence(Mechanism::Inventory),
        "order" => runner.check_order(),
        "bridge" => runner.check_bridge(),
        "cargo-features" => runner.check_cargo_features(),
        "explicit" => runner.check_explicit(),
        "size" => runner.check_size(),
        "all" => {
            runner.check_presence(Mechanism::Linkme);
            runner.check_presence(Mechanism::Inventory);
            runner.check_order();
            runner.check_bridge();
            runner.check_cargo_features();
            runner.check_explicit();
            runner.check_size();
        }
        other => {
            eprintln!(
                "unknown check `{other}`; expected linkme, inventory, order, bridge, cargo-features, explicit, size or all"
            );
            return ExitCode::from(2);
        }
    }
    println!("\nSUMMARY {} FAIL", runner.failures);
    if runner.failures == 0 { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}

#[derive(Clone, Copy)]
enum Mechanism {
    Linkme,
    Inventory,
}

impl Mechanism {
    fn name(self) -> &'static str {
        match self {
            Mechanism::Linkme => "linkme",
            Mechanism::Inventory => "inventory",
        }
    }
    fn number(self) -> u8 {
        match self {
            Mechanism::Linkme => 1,
            Mechanism::Inventory => 2,
        }
    }
    fn feature_crate(self) -> &'static str {
        match self {
            Mechanism::Linkme => "feature_a_linkme",
            Mechanism::Inventory => "feature_a_inventory",
        }
    }
    fn items(self, items: &Items) -> &[String] {
        match self {
            Mechanism::Linkme => &items.linkme,
            Mechanism::Inventory => &items.inventory,
        }
    }
}

/// One `ITEMS` line printed by an app-matrix binary or test.
struct Items {
    profile: &'static str,
    bin: String,
    ctx: String,
    linkme: Vec<String>,
    inventory: Vec<String>,
}

/// One `ORDER` line printed by order_ab / order_ba.
struct Order {
    profile: &'static str,
    bin: String,
    linkme_raw: Vec<String>,
    inventory_raw: Vec<String>,
    positioned_raw: Vec<String>,
    linkme_sorted: Vec<String>,
    inventory_sorted: Vec<String>,
}

/// Everything observed from app-matrix in all profiles; collected once per runner process.
#[derive(Default)]
struct Matrix {
    items: Vec<Items>,
    orders: Vec<Order>,
    /// `profile: warning line` from every app-matrix build and test build.
    warnings: Vec<String>,
    /// (profile, binary, size in bytes)
    sizes: Vec<(&'static str, &'static str, u64)>,
    /// (profile, binary, stdout) of the size_* binaries.
    size_outputs: Vec<(&'static str, &'static str, String)>,
}

#[derive(Default)]
struct Runner {
    failures: u32,
    matrix: Option<Matrix>,
}

impl Runner {
    fn check(&mut self, ok: bool, what: impl AsRef<str>) {
        if ok {
            println!("PASS {}", what.as_ref());
        } else {
            self.failures += 1;
            println!("FAIL {}", what.as_ref());
        }
    }

    fn header(&self) {
        let cargo_version = exec_ok(&mut cargo(&["-V"])).stdout;
        let rustc_version = exec_ok(Command::new("rustc").arg("-V")).stdout;
        println!("toolchain: {} / {}", cargo_version.trim(), rustc_version.trim());
    }

    /// Runs `f` with the app-matrix observations, collecting them on first use.
    fn with_matrix(&mut self, f: impl FnOnce(&mut Self, &Matrix)) {
        let matrix = self.matrix.take().unwrap_or_else(collect_matrix);
        f(self, &matrix);
        self.matrix = Some(matrix);
    }

    // ---------------------------------------------------------------- checks 1 and 2

    fn check_presence(&mut self, mech: Mechanism) {
        let name = mech.name();
        println!(
            "\n=== check {}: {name}: does feature A (2 items) appear? rows = how the target names it ===",
            mech.number()
        );
        self.with_matrix(|r, m| {
            println!("  {:<14} {:<17} {}", "target", "context", PROFILES.map(|p| format!("{p:<17}")).join(""));
            for (bin, ctx, expected) in EXPECTED {
                let cells: Vec<Option<bool>> = PROFILES
                    .iter()
                    .map(|p| {
                        m.items.iter().find(|i| i.profile == *p && i.bin == bin && i.ctx == ctx).map(|i| {
                            let seen = mech.items(i);
                            seen.iter().any(|n| n == "a.first") && seen.iter().any(|n| n == "a.second")
                        })
                    })
                    .collect();
                let row: String = cells
                    .iter()
                    .map(|c| {
                        let cell = match c {
                            Some(true) => "present",
                            Some(false) => "absent",
                            None => "NOT RUN",
                        };
                        format!("{cell:<17}")
                    })
                    .collect();
                println!("  {bin:<14} {ctx:<17} {row}");
                let ok = cells.iter().all(|c| *c == Some(expected));
                let verdict = if expected { "present" } else { "absent" };
                r.check(ok, format!("{name}: {bin} ({ctx}): feature A {verdict} in all 5 profiles"));
            }
        });

        // Why: the linker command line of the dev binaries, and what rustc's symbols.o references.
        let krate = mech.feature_crate();
        let deponly = link_args("deponly", false);
        let use_as = link_args("use_as", true);
        let on_line = |args: &str| args.contains(&format!("lib{krate}-"));
        self.check(
            !on_line(&deponly) && on_line(&use_as),
            format!("{name}: link line (dev): lib{krate}-*.rlib is absent for deponly and present for use_as"),
        );
        match symbols_o_references(&use_as, krate) {
            Some(refs) if !refs.is_empty() => {
                println!("RESULT {name}: rustc's symbols.o for use_as has undefined references to {krate}'s #[used] statics:");
                for symbol in &refs {
                    println!("    {symbol}");
                }
            }
            Some(_) => self.check(false, format!("{name}: symbols.o for use_as references {krate}")),
            None => println!("RESULT {name}: symbols.o inspection inconclusive (dumpbin.exe not found)"),
        }

        // Inside `cargo test` of the crate that owns the extension point.
        let unit = exec_ok(&mut cargo(&["test", "-q", "-p", "kernel", "--lib", "--", "--nocapture"]));
        let line = unit.stdout.lines().find(|l| l.starts_with("RESULT kernel-unit-test")).unwrap_or("(no RESULT line)");
        println!("{line}");
        match mech {
            Mechanism::Linkme => self.check(
                line.contains("linkme=panic(duplicate #[distributed_slice] with name \"LINKME_ITEMS\")"),
                "linkme: kernel's own unit test with feature A as dev-dependency holds two kernel copies; touching the slice panics (duplicate #[distributed_slice])",
            ),
            Mechanism::Inventory => self.check(
                line.contains("inventory=0-items"),
                "inventory: kernel's own unit test with feature A as dev-dependency sees 0 items (they went to the other kernel copy's registry)",
            ),
        }
        if let Mechanism::Linkme = mech {
            let doc = exec(&mut cargo(&["test", "-q", "-p", "kernel", "--doc"]));
            self.check(
                doc.ok,
                "linkme: kernel doctests: a merged doctest that never names feature A still sees it (another example linked it); a standalone_crate doctest sees nothing",
            );
            // Slice names are program-wide: two unrelated crates declaring `S00`.
            exec_ok(&mut cargo(&["build", "-q", "-p", "app-many-slices", "--bin", "clash"]));
            let clash = run_bin("dev", "clash");
            println!("{}", clash.trim());
            let panic = "panic(duplicate #[distributed_slice] with name \"S00\")";
            self.check(
                clash.matches(panic).count() == 2,
                "linkme: two unrelated crates declaring a slice with the same identifier make every read of either slice panic",
            );
        }

        // Cargo's own unused-dependency lint (warn by default in this cargo) flags a package
        // whose targets never name a dependency.
        let relay = exec_ok(&mut cargo(&["build", "-p", "relay-unref"]));
        let flagged = relay.stderr.contains(&format!("unused dependency `{}`", krate.replace('_', "-")));
        self.check(
            flagged,
            format!("{name}: cargo warns `unused dependency` for relay-unref, which lists {krate} without naming it"),
        );
        self.with_matrix(|r, m| {
            let unused: Vec<&String> = m.warnings.iter().filter(|w| w.contains("unused dependency")).collect();
            r.check(
                unused.is_empty(),
                "no unused-dependency warning for app-matrix although its deponly binary never names feature A (the lint is per package, not per binary)",
            );
        });
    }

    // ---------------------------------------------------------------- check 3

    fn check_order(&mut self) {
        println!("\n=== check 3: iteration order (A = a.first p20, a.second p-5; B = b.first p0, b.second p20) ===");
        self.with_matrix(|r, m| {
            println!("  {:<17} {:<9} {:<36} {:<36} {}", "profile", "binary", "linkme raw", "inventory raw", "positioned raw");
            for o in &m.orders {
                println!(
                    "  {:<17} {:<9} {:<36} {:<36} {}",
                    o.profile,
                    o.bin,
                    o.linkme_raw.join(","),
                    o.inventory_raw.join(","),
                    o.positioned_raw.join(",")
                );
            }
            let first = &m.orders[0].linkme_sorted;
            let same = m.orders.iter().all(|o| &o.linkme_sorted == first && &o.inventory_sorted == first);
            r.check(
                same,
                format!(
                    "sorted by (priority, name), both mechanisms give {} in every profile and use order",
                    first.join(",")
                ),
            );
            // Which feature comes first in the raw linkme slice, per profile and binary.
            let first = |profile: &str, bin: &str| -> String {
                m.orders
                    .iter()
                    .find(|o| o.profile == profile && o.bin == bin)
                    .and_then(|o| o.linkme_raw.first())
                    .map(|n| n[..1].to_uppercase())
                    .unwrap_or_else(|| "?".to_string())
            };
            let firsts: Vec<String> = PROFILES
                .iter()
                .map(|p| format!("{p}: ab->{} ba->{}", first(p, "order_ab"), first(p, "order_ba")))
                .collect();
            println!("RESULT feature first in raw linkme order: {}", firsts.join(", "));
            let non_lto = ["dev", "release", "release-cgu1"];
            r.check(
                non_lto.iter().all(|p| first(p, "order_ab") == "B" && first(p, "order_ba") == "A"),
                "without LTO the raw order is the link line order, which is the reverse of the order the binary names the crates (order_ab: B first, order_ba: A first)",
            );
            r.check(
                ["release-lto", "release-lto-cgu1"].iter().all(|p| first(p, "order_ab") == "A" && first(p, "order_ba") == "A"),
                "with fat LTO the raw order ignores naming order: A first in both (upstream modules are merged sorted by object name)",
            );
            let within = m.orders.iter().all(|o| {
                let pos = |n: &str| o.linkme_raw.iter().position(|x| x == n);
                pos("a.first") < pos("a.second") && pos("b.first") < pos("b.second")
            });
            r.check(within, "within one crate, linkme keeps declaration order in every run");
            let reversed = m
                .orders
                .iter()
                .filter(|o| o.inventory_raw.iter().rev().eq(o.linkme_raw.iter()))
                .count();
            println!(
                "RESULT inventory raw order is the exact reverse of linkme raw order in {reversed}/{} runs",
                m.orders.len()
            );
            let positioned = &m.orders[0].positioned_raw;
            let constant = m.orders.iter().all(|o| &o.positioned_raw == positioned);
            println!(
                "RESULT linkme positional form #[distributed_slice(S, N)]: {} in every run: {constant}",
                positioned.join(",")
            );
        });
        let ab = rlib_order(&link_args("order_ab", false));
        let ba = rlib_order(&link_args("order_ba", false));
        println!("RESULT link line (dev) order_ab: {}", ab.join(" "));
        println!("RESULT link line (dev) order_ba: {}", ba.join(" "));
    }

    // ---------------------------------------------------------------- check 4

    fn check_bridge(&mut self) {
        println!("\n=== check 4: runtime bridge (bridge-ab needs Greeter from A and Audit from B) ===");
        let tree = exec_ok(&mut cargo(&["tree", "-p", "app-bridge-no-b", "-e", "normal", "--prefix", "none"]));
        let mut workspace_crates: Vec<&str> = tree
            .stdout
            .lines()
            .filter(|l| l.contains(" (") && l.contains("registration"))
            .filter_map(|l| l.split(' ').next())
            .collect();
        workspace_crates.sort_unstable();
        workspace_crates.dedup();
        println!("  workspace crates in app-bridge-no-b's graph: {}", workspace_crates.join(", "));
        self.check(
            !tree.stdout.lines().any(|l| l.starts_with("feature-b ")),
            "feature-b is not in app-bridge-no-b's dependency graph",
        );
        let cases: [(&str, &[&str], &str); 4] = [
            (
                "full",
                &[r#"active=["bridge-ab"]"#, r#"audit=Some(["greeted world"])"#],
                "A + B + bridge: bridge active, the greeting is audited",
            ),
            (
                "a_and_b",
                &["active=[] skipped=[]", "audit=Some([])"],
                "A + B without bridge: both work, nothing integrates them",
            ),
            (
                "a_and_bridge",
                &[r#"skipped=[("bridge-ab", ["Audit"])]"#, r#"greeting=Some("hello, world") audit=None"#],
                "A + bridge, B absent: bridge skipped (missing Audit), A works unaudited",
            ),
            (
                "bridge_only",
                &["features=[]", r#"skipped=[("bridge-ab", ["Greeter", "Audit"])]"#],
                "bridge alone: skipped, missing Greeter and Audit",
            ),
        ];
        for profile in ["dev", "release-lto-cgu1"] {
            exec_ok(&mut cargo(&["build", "-p", "app-bridge", "-p", "app-bridge-no-b", "--profile", profile]));
            for (bin, needles, what) in cases {
                let out = run_bin(profile, bin);
                let line = out.lines().find(|l| l.starts_with("BRIDGE")).unwrap_or("(no BRIDGE line)").to_string();
                println!("  {profile}: {line}");
                self.check(needles.iter().all(|n| line.contains(n)), format!("{profile}: {what}"));
            }
        }
    }

    // ---------------------------------------------------------------- check 5

    fn check_cargo_features(&mut self) {
        println!("\n=== check 5: Cargo-level activation (each app built alone with -p) ===");
        let cases: [(&str, &str, &str); 7] = [
            (
                "cb-app-direct-b",
                "a(integration=off) b(extras=off)",
                "A and B both direct deps, A's b-integration not enabled: integration off",
            ),
            (
                "cb-app-enable",
                "a(integration=on, sees b(extras=off)) b(extras=off)",
                "app enables cb-a/b-integration explicitly: integration on",
            ),
            (
                "cb-app-weak",
                "a(integration=off) b(extras=off)",
                "app enables cb-a/b-extras = [\"cb-b?/extras\"] and depends on B directly: weak feature does nothing",
            ),
            (
                "cb-app-weak-plus",
                "a(integration=on, sees b(extras=on)) b(extras=on)",
                "b-extras + b-integration: the weak feature fires, and the app's own cb-b gets extras too (one unified cb-b)",
            ),
            ("cb-app-facade-a", "facade[a(integration=off)]", "facade feature a only: integration off"),
            (
                "cb-app-facade-ab",
                "facade[a(integration=on, sees b(extras=off)) b(extras=off)]",
                "facade features a + b: weak cb-a?/b-integration turns the integration on",
            ),
            (
                "cb-app-facade-a-direct-b",
                "facade[a(integration=off)] b(extras=off)",
                "facade feature a + B as a direct dep of the app: integration off",
            ),
        ];
        for (package, expected, what) in cases {
            let tree = exec_ok(&mut cargo(&["tree", "-e", "features", "-p", package]));
            println!("  $ cargo tree -e features -p {package}");
            for line in tree.stdout.lines() {
                println!("    {line}");
            }
            exec_ok(&mut cargo(&["build", "-p", package]));
            let line = run_bin("dev", package);
            let line = line.trim();
            println!("  {line}");
            self.check(line.ends_with(expected), format!("{package}: {what}"));
        }

        // One cargo invocation selecting two apps resolves features once for both.
        exec_ok(&mut cargo(&["build", "-p", "cb-app-direct-b", "-p", "cb-app-enable"]));
        let unified = run_bin("dev", "cb-app-direct-b");
        println!("  after `cargo build -p cb-app-direct-b -p cb-app-enable`: {}", unified.trim());
        self.check(
            unified.contains("a(integration=on"),
            "building cb-app-direct-b together with cb-app-enable unifies cb-a's features: direct-b's binary gets the integration",
        );
        // Cargo's per-package unification setting; on nightly it also needs `-Z`.
        let nightly = exec_ok(&mut cargo(&["-V"])).stdout.contains("nightly");
        let mut args = vec!["build", "-p", "cb-app-direct-b", "-p", "cb-app-enable"];
        args.extend(["--config", "resolver.feature-unification=\"package\""]);
        if nightly {
            args.push("-Zfeature-unification");
        }
        let config = exec(&mut cargo(&args));
        let label = format!("`cargo {}`", args.join(" "));
        if config.ok {
            let line = run_bin("dev", "cb-app-direct-b");
            let said: Vec<&str> = config.stderr.lines().filter(|l| l.contains("warning")).collect();
            println!(
                "RESULT after {label}: {} {}",
                line.trim(),
                if said.is_empty() { String::new() } else { format!("(cargo: {})", said.join(" / ")) }
            );
        } else {
            let first_error = config.stderr.lines().find(|l| l.contains("error")).unwrap_or("(no error line)");
            println!("RESULT {label} rejected: {first_error}");
        }
        exec_ok(&mut cargo(&["build", "-p", "cb-app-direct-b"]));
    }

    // ---------------------------------------------------------------- check 6

    fn check_explicit(&mut self) {
        println!("\n=== check 6: explicit registration (Bevy-style App::add) ===");
        exec_ok(&mut cargo(&["build", "-p", "app-explicit"]));
        let cases: [(&str, &[&str], &str); 3] = [
            (
                "explicit_full",
                &[r#"log=["bridge-ab active"]"#, r#"audit=Some(["greeted world"])"#],
                "App::add(A).add(B).add(BridgeAB): bridge active",
            ),
            (
                "explicit_no_b",
                &[r#"bridge-ab skipped, missing [\"Audit\"]"#, "duplicate feature-a ignored"],
                "forgetting B compiles; the bridge skips itself at runtime; a duplicate add is caught at runtime",
            ),
            (
                "typed_full",
                &[r#"log=["bridge-ab active"]"#, r#"audit=Some(["greeted world"])"#],
                "TypedApp: bridge added before its providers still builds",
            ),
        ];
        for (bin, needles, what) in cases {
            let out = run_bin("dev", bin);
            let line = out.lines().find(|l| l.starts_with("EXPLICIT")).unwrap_or("(no EXPLICIT line)").to_string();
            println!("  {line}");
            self.check(needles.iter().all(|n| line.contains(n)), format!("{bin}: {what}"));
        }
        let doc = exec(&mut cargo(&["test", "-q", "-p", "kernel", "--doc"]));
        self.check(
            doc.ok,
            "kernel::explicit doctests: compile_fail E0277 for a missing provider, E0308 for a conditional add",
        );
        let must_fail: [(&str, &str, &str); 6] = [
            ("typed-missing-b", "error[E0277]", "TypedApp with A + BridgeAB and no B"),
            // stable reports E0283 (listing both candidate impls), nightly 1.102 reports E0282
            (
                "typed-duplicate-provider",
                "]: type annotations needed",
                "TypedApp where an app plugin overrides Greeter",
            ),
            ("linkme-wrong-type", "error[E0308]", "linkme element of the wrong type"),
            ("inventory-not-collected", "error[E0277]", "inventory::submit! of a type without collect!"),
            (
                "deny-unused-dep",
                "error: unused dependency `feature-a-linkme`",
                "feature crate listed but never named, with [lints.cargo] unused_dependencies = \"deny\"",
            ),
            (
                "linkme-same-crate-forbid",
                "error: usage of the unsafe `link_section` attribute",
                "#![forbid(unsafe_code)] with a linkme element in the crate that declares the slice",
            ),
        ];
        for (member, code, what) in must_fail {
            let out = exec(&mut cargo(&["build", "--manifest-path", "compile-fail/Cargo.toml", "-p", member]));
            let rejected = !out.ok && out.stderr.contains(code);
            self.check(rejected, format!("does not build ({code}): {what} [compile-fail/{member}]"));
            for line in error_excerpt(&out.stderr) {
                println!("    {line}");
            }
        }
    }

    // ---------------------------------------------------------------- check 7

    fn check_size(&mut self) {
        println!("\n=== check 7: binary sizes (bytes) and linker warnings ===");
        self.with_matrix(|r, m| {
            println!("  {:<15} {}", "binary", PROFILES.map(|p| format!("{p:>17}")).join(""));
            for bin in SIZE_BINS {
                let row: String = PROFILES
                    .iter()
                    .map(|p| {
                        let size = m.sizes.iter().find(|(pp, b, _)| pp == p && *b == bin).map(|s| s.2).unwrap_or(0);
                        format!("{size:>17}")
                    })
                    .collect();
                println!("  {bin:<15} {row}");
            }
            for (label, bin) in [("linkme", "size_linkme"), ("inventory", "size_inventory")] {
                let deltas: Vec<String> = PROFILES
                    .iter()
                    .map(|p| {
                        let size = |b: &str| m.sizes.iter().find(|(pp, bb, _)| pp == p && *bb == b).map(|s| s.2 as i64).unwrap_or(0);
                        format!("{p}={:+}", size(bin) - size("size_none"))
                    })
                    .collect();
                println!("RESULT {label}: {bin} minus size_none: {}", deltas.join(" "));
            }
            let sections: Vec<String> = ["size_none", "size_linkme", "size_inventory"]
                .iter()
                .map(|bin| format!("{bin}={}", pe_sections(&exe("release", bin)).map_or("?".to_string(), |n| n.to_string())))
                .collect();
            println!(
                "RESULT PE sections (release): {} (kernel declares 4 linkme slices = 8 sections in every binary linking it)",
                sections.join(" ")
            );
            let outputs_ok = m.size_outputs.iter().all(|(_, bin, out)| match *bin {
                "size_none" => out.contains("SIZE none [a.first,a.second]"),
                "size_linkme" => out.contains("SIZE linkme [a.first,a.second]"),
                _ => out.contains("SIZE inventory [a.second,a.first]"),
            });
            r.check(outputs_ok, "size_* binaries print the expected registrations in every profile");
            let linker: Vec<&String> = m.warnings.iter().filter(|w| w.contains("linker")).collect();
            for w in &linker {
                println!("    {w}");
            }
            r.check(
                linker.is_empty(),
                "no linker warnings in any app-matrix build (5 profiles, binaries and test harnesses; linker_messages is warn by default)",
            );
            if !m.warnings.is_empty() {
                println!("RESULT other warnings during app-matrix builds: {}", m.warnings.len());
                for w in &m.warnings {
                    println!("    {w}");
                }
            }
        });
        // Each linkme slice is its own pair of PE sections; the PE format documentation says
        // the Windows loader accepts at most 96 sections.
        exec_ok(&mut cargo(&["build", "-p", "app-many-slices", "--release"]));
        let many = run_bin("release", "app-many-slices");
        let many = many.trim();
        let size = std::fs::metadata(exe("release", "app-many-slices")).map(|m| m.len()).unwrap_or(0);
        println!("  {many} exe_bytes={size}");
        let sections: u32 = field(many, "pe_sections").and_then(|s| s.parse().ok()).unwrap_or(0);
        self.check(
            many.contains("elements=64") && sections > 96,
            format!("64 linkme slices give {sections} PE sections; the executable loads and sees all 64 elements"),
        );
        // Positive control: a real link.exe warning does surface through the same pipeline.
        let bin_src = root().join("app-matrix/src/bin/use_as.rs");
        touch(&bin_src);
        let control = exec(&mut cargo(&[
            "rustc", "-p", "app-matrix", "--bin", "use_as", "--profile", "release", "--", "-C", "link-arg=/INCREMENTAL",
        ]));
        touch(&bin_src);
        let lnk = control.stderr.lines().find(|l| l.contains("LNK4075")).unwrap_or("(none)").trim().to_string();
        println!("  positive control: {lnk}");
        self.check(lnk.contains("LNK4075"), "positive control: rustc shows a real link.exe warning (LNK4075 from /INCREMENTAL)");
        // The allow-by-default informational lint, for the LTO build of both mechanisms.
        touch(&bin_src);
        let info = exec_ok(&mut cargo(&[
            "rustc", "-p", "app-matrix", "--bin", "use_as", "--profile", "release-lto", "--", "-W", "linker-info",
        ]));
        touch(&bin_src);
        self.check(
            !info.stderr.contains("linker"),
            "use_as (linkme + inventory, fat LTO) with -W linker-info: no informational linker output either",
        );
    }
}

// ---------------------------------------------------------------- collection

fn collect_matrix() -> Matrix {
    let mut m = Matrix::default();
    for profile in PROFILES {
        progress(&format!("building app-matrix binaries ({profile})"));
        let build = exec_ok(&mut cargo(&["build", "-p", "app-matrix", "--bins", "--profile", profile]));
        m.warnings.extend(warning_lines(&build.stderr).map(|w| format!("{profile}: {w}")));
        for bin in MATRIX_BINS {
            let out = run_bin(profile, bin);
            m.items.extend(out.lines().filter_map(|l| parse_items(profile, l)));
        }
        for bin in ["order_ab", "order_ba"] {
            let out = run_bin(profile, bin);
            m.orders.extend(out.lines().filter_map(|l| parse_order(profile, l)));
        }
        for bin in SIZE_BINS {
            let size = std::fs::metadata(exe(profile, bin)).map(|md| md.len()).unwrap_or(0);
            m.sizes.push((profile, bin, size));
            if bin.starts_with("size_") {
                m.size_outputs.push((profile, bin, run_bin(profile, bin)));
            }
        }
        progress(&format!("running app-matrix tests ({profile})"));
        let test = exec_ok(&mut cargo(&[
            "test", "-p", "app-matrix", "--profile", profile, "--", "--nocapture", "--test-threads=1",
        ]));
        m.warnings.extend(warning_lines(&test.stderr).map(|w| format!("{profile} (test): {w}")));
        m.items.extend(test.stdout.lines().filter_map(|l| parse_items(profile, l)));
    }
    m
}

fn field<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    line.split(' ').find_map(|part| part.strip_prefix(key)?.strip_prefix('='))
}

fn list(value: &str) -> Vec<String> {
    value
        .trim_start_matches('[')
        .trim_end_matches(']')
        .split(',')
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .collect()
}

/// The text from `tag` on: without `-q`, libtest prints `test tests::report ... ` on the same
/// line before the test's own output.
fn tagged<'a>(line: &'a str, tag: &str) -> Option<&'a str> {
    line.find(tag).map(|i| &line[i + tag.len()..])
}

fn parse_items(profile: &'static str, line: &str) -> Option<Items> {
    let line = tagged(line, "ITEMS ")?;
    Some(Items {
        profile,
        bin: field(line, "bin")?.to_string(),
        ctx: field(line, "ctx")?.to_string(),
        linkme: list(field(line, "linkme")?),
        inventory: list(field(line, "inventory")?),
    })
}

fn parse_order(profile: &'static str, line: &str) -> Option<Order> {
    let line = tagged(line, "ORDER ")?;
    Some(Order {
        profile,
        bin: field(line, "bin")?.to_string(),
        linkme_raw: list(field(line, "linkme_raw")?),
        inventory_raw: list(field(line, "inventory_raw")?),
        positioned_raw: list(field(line, "positioned_raw")?),
        linkme_sorted: list(field(line, "linkme_sorted")?),
        inventory_sorted: list(field(line, "inventory_sorted")?),
    })
}

fn warning_lines(stderr: &str) -> impl Iterator<Item = &str> {
    stderr
        .lines()
        .map(str::trim)
        .filter(|l| l.starts_with("warning") && !l.contains(" generated "))
}

/// The first error block of a failed build, without the "other types implement" listings.
fn error_excerpt(stderr: &str) -> Vec<&str> {
    let mut lines = Vec::new();
    let mut started = false;
    for line in stderr.lines() {
        if line.starts_with("error") && !line.starts_with("error: could not") {
            started = true;
        }
        if !started {
            continue;
        }
        if line.starts_with("help: the following other types") || line.starts_with("For more information") {
            break;
        }
        if !line.trim().is_empty() && line.trim() != "|" {
            lines.push(line);
        }
        if lines.len() >= 14 {
            break;
        }
    }
    lines
}

// ---------------------------------------------------------------- linker evidence

/// `--print link-args` of an app-matrix binary (dev profile). The source file is touched so
/// cargo relinks even when the binary is up to date. With `save_temps`, rustc keeps its
/// temporary directory, including the synthetic `symbols.o`.
fn link_args(bin: &str, save_temps: bool) -> String {
    touch(&root().join(format!("app-matrix/src/bin/{bin}.rs")));
    let mut args = vec!["rustc", "-q", "-p", "app-matrix", "--bin", bin, "--profile", "dev", "--", "--print", "link-args"];
    if save_temps {
        args.extend(["-C", "save-temps"]);
    }
    let out = exec_ok(&mut cargo(&args)).stdout;
    // Leave the binary to be rebuilt with normal flags by the next ordinary build.
    touch(&root().join(format!("app-matrix/src/bin/{bin}.rs")));
    out
}

fn link_tokens(args: &str) -> impl Iterator<Item = &str> {
    args.split(|c: char| c == '"' || c.is_whitespace()).filter(|t| !t.is_empty())
}

/// Workspace rlibs on a link line, in order, as crate names.
fn rlib_order(args: &str) -> Vec<String> {
    link_tokens(args)
        .filter(|t| t.ends_with(".rlib"))
        .filter_map(|t| {
            let file = t.rsplit(['/', '\\']).next()?;
            let name = file.strip_prefix("lib")?.split('-').next()?;
            let ours = name.starts_with("feature_") || name.starts_with("relay_") || name == "kernel";
            ours.then(|| name.to_string())
        })
        .collect()
}

/// Undefined symbols mentioning `krate` in the `symbols.o` named on the link line.
fn symbols_o_references(args: &str, krate: &str) -> Option<Vec<String>> {
    let symbols_o = link_tokens(args).find(|t| t.ends_with("symbols.o"))?;
    let dumpbin = find_dumpbin()?;
    let out = exec(Command::new(dumpbin).args(["/nologo", "/symbols", symbols_o]));
    Some(
        out.stdout
            .lines()
            .filter(|l| l.contains("UNDEF") && l.contains(krate))
            .map(|l| l.rsplit('|').next().unwrap_or(l).trim().to_string())
            .collect(),
    )
}

/// NumberOfSections from a PE image's COFF header.
fn pe_sections(path: &Path) -> Option<u16> {
    let image = std::fs::read(path).ok()?;
    let pe = u32::from_le_bytes(image.get(0x3c..0x40)?.try_into().ok()?) as usize;
    (image.get(pe..pe + 4)? == b"PE\0\0").then_some(())?;
    Some(u16::from_le_bytes([*image.get(pe + 6)?, *image.get(pe + 7)?]))
}

/// dumpbin.exe from a standard Visual Studio installation, if present.
fn find_dumpbin() -> Option<PathBuf> {
    let children = |p: &Path| -> Vec<PathBuf> {
        std::fs::read_dir(p).map(|rd| rd.flatten().map(|e| e.path()).collect()).unwrap_or_default()
    };
    for base in [r"C:\Program Files\Microsoft Visual Studio", r"C:\Program Files (x86)\Microsoft Visual Studio"] {
        for year in children(Path::new(base)) {
            for edition in children(&year) {
                for version in children(&edition.join(r"VC\Tools\MSVC")) {
                    let candidate = version.join(r"bin\Hostx64\x64\dumpbin.exe");
                    if candidate.exists() {
                        return Some(candidate);
                    }
                }
            }
        }
    }
    None
}

// ---------------------------------------------------------------- process helpers

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().expect("runner lives inside the workspace").to_path_buf()
}

/// The cargo that runs this process (`CARGO` is set by `cargo run`), so `+stable` /
/// `+nightly` carries over to every inner build.
fn cargo(args: &[&str]) -> Command {
    let program = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let mut cmd = Command::new(program);
    cmd.args(args).current_dir(root());
    cmd
}

struct Out {
    ok: bool,
    stdout: String,
    stderr: String,
}

fn exec(cmd: &mut Command) -> Out {
    let output = cmd.output().unwrap_or_else(|e| panic!("cannot spawn {cmd:?}: {e}"));
    Out {
        ok: output.status.success(),
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
    }
}

fn exec_ok(cmd: &mut Command) -> Out {
    let out = exec(cmd);
    if !out.ok {
        panic!("command failed: {cmd:?}\n--- stderr\n{}\n--- stdout\n{}", out.stderr, out.stdout);
    }
    out
}

fn profile_dir(profile: &str) -> &str {
    if profile == "dev" { "debug" } else { profile }
}

fn exe(profile: &str, bin: &str) -> PathBuf {
    root()
        .join("target")
        .join(profile_dir(profile))
        .join(format!("{bin}{}", std::env::consts::EXE_SUFFIX))
}

fn run_bin(profile: &str, bin: &str) -> String {
    exec_ok(&mut Command::new(exe(profile, bin))).stdout
}

fn touch(path: &Path) {
    let file = std::fs::File::options().write(true).open(path).unwrap_or_else(|e| panic!("open {path:?}: {e}"));
    file.set_modified(SystemTime::now()).unwrap_or_else(|e| panic!("set mtime of {path:?}: {e}"));
}

fn progress(msg: &str) {
    eprintln!("[runner] {msg}");
}
