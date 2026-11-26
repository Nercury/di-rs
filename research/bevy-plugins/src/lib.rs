//! Bevy's plugin and ECS mechanisms (bevy_app 0.20.1 + bevy_ecs 0.20.1, no rendering, no
//! full `bevy`) checked as prior art for "Rust code composable as plugins" and for
//! ownership-driven lifetimes (the model of the `di` crate: `attach`, `bridge`, `when_ready`).
//!
//! Every check is a section of the `demo` binary (`src/bin/demo/`). Each prints one
//! `PASS`, `FAIL` or `RESULT` line per sub-check, preceded by the indented event trace it
//! is based on. Scenarios that are expected to panic or hang run in a child process
//! (the demo re-executes itself with `scenario <name>`), so the output shows the real
//! panic message, the exit code, and which lifecycle phase was reached before the panic.
//!
//! | Check | What it demonstrates | Command |
//! |---|---|---|
//! | 1 | Plugin lifecycle: `build` / `ready` / `finish` / `cleanup` order, nested plugins, a plugin added during `finish`, `App::update` without `finish`, `PluginGroupBuilder` `set` / `disable` / `add_before` / `add_after`, duplicate plugins and `is_unique` | `cargo +stable run --bin demo -- 1` |
//! | 2 | Plugin dependencies: `is_plugin_added` / `get_added_plugins` checks in `build` vs `finish`, auto-adding a dependency, implicit dependencies through resources, a dependency awaited through `ready` | `cargo +stable run --bin demo -- 2` |
//! | 3 | Dependency injection into systems: `Res`, `ResMut`, `Option<Res>`, `If<Res>`, `Single`, and what a missing resource does (default handler, `warn` handler, run conditions, observers) | `cargo +stable run --bin demo -- 3` |
//! | 3 (multi-threaded executor) | Same as 3 with `bevy_ecs/multi_threaded`, the executor the full `bevy` crate uses | `cargo +stable run --bin demo --features multi_threaded -- 3` |
//! | 3 (type names) | Same as 3 with `bevy_ecs/debug`, which keeps system and parameter names in error messages (off by default, also in the full `bevy` crate) | `cargo +stable run --bin demo --features debug -- 3` |
//! | 4 | Required components (`#[require]`, the analog of `attach`), component hooks and lifecycle observers (analogs of `when_ready` and teardown) and their exact order | `cargo +stable run --bin demo -- 4` |
//! | 5 | Relationships: `ChildOf` / `Children` and custom relationships with and without `linked_spawn` (the analog of "a child lives as long as its parent") | `cargo +stable run --bin demo -- 5` |
//! | 6 | Bridge analogs: work that runs only while resources or components from two plugins coexist (run conditions, `If`, a bridge plugin deciding in `finish`, resource observers, component-pair observers, bridge entities owned by both sides) | `cargo +stable run --bin demo -- 6` |
//! | all | Checks 1 to 6 in one run | `cargo +stable run --bin demo -- all` |
//! | must-not-compile | Compile-time rejections, with the compiler error printed for each case | `cargo +stable test --doc -- --nocapture` |
//! | 7 | Cold build time, incremental rebuild time and binary size (debug and release) of the demo and of smaller probes (`probes/`) | `cargo +stable run -p measure --release` |
//!
//! Check 7 builds each probe cold (fresh target directory under `target/measure/`,
//! registry sources already downloaded) three times in interleaved rounds, then rebuilds it
//! three times after changing one string literal through the `DEMO_EDIT_MARKER` environment
//! variable that every probe reads with `option_env!` (cargo recompiles only the probe
//! crate, no source file is touched). It reports wall time (best and median), CPU time of
//! cargo and all compiler processes (collected with a Windows job object, the only unsafe
//! code in this build, isolated in `measure`), crates compiled, and executable size. CPU
//! time is reported because other builds on the same machine inflate wall time; the
//! number of their `rustc` processes seen around each sample is printed as well.
//! The probes are: `baseline` (no dependencies), `ecs` (bevy_ecs with default features
//! off), `app` (bevy_app + bevy_ecs, default features off), `app-default` (the same code
//! with default features on) and `demo` (this crate's demo binary).
//! `cargo +stable run -p measure --release -- demo` measures one probe. The probes are
//! workspace members only for the measurement: a plain `cargo build --workspace` unifies
//! their features with the demo's and does not reflect their standalone cost.
//!
//! # Must-not-compile checks
//!
//! The examples below are `compile_fail` doctests, pinned to an error code where the
//! compiler gives one, so the doctest fails if the code starts compiling.
//! `cargo +stable test --doc -- --nocapture` prints the full compiler error of each one.
//!
//! A plugin must be `Send + Sync + 'static` (check 1), so it cannot hold an `Rc`:
//!
//! ```compile_fail,E0277
//! use bevy_app::{App, Plugin};
//! use std::rc::Rc;
//!
//! struct RcPlugin(Rc<u32>);
//!
//! impl Plugin for RcPlugin {
//!     fn build(&self, _app: &mut App) {}
//! }
//! ```
//!
//! `Res<T>` only accepts resource types (check 3). Presence is checked at run time, but the
//! kind of thing injected is checked by the compiler:
//!
//! ```compile_fail,E0277
//! use bevy_app::{App, Update};
//! use bevy_ecs::prelude::*;
//!
//! struct NotAResource;
//!
//! fn system(_value: Res<NotAResource>) {}
//!
//! App::new().add_systems(Update, system);
//! ```
//!
//! A required component needs a constructor (check 4). Without `Default` and without an
//! explicit value in `#[require(...)]`, the derive does not compile:
//!
//! ```compile_fail,E0277
//! use bevy_ecs::prelude::*;
//!
//! #[derive(Component)]
//! struct NoDefault(u32);
//!
//! #[derive(Component)]
//! #[require(NoDefault)]
//! struct Parent;
//! ```
//!
//! The `on_replace` hook and the `Replace` lifecycle event were renamed to `on_discard` and
//! `Discard` (check 4); the old hook name is rejected by the derive:
//!
//! ```compile_fail
//! use bevy_ecs::lifecycle::HookContext;
//! use bevy_ecs::prelude::*;
//! use bevy_ecs::world::DeferredWorld;
//!
//! fn hook(_world: DeferredWorld, _context: HookContext) {}
//!
//! #[derive(Component)]
//! #[component(on_replace = hook)]
//! struct Tracked;
//! ```
//!
//! Run conditions have no `.and()` combinator in 0.20.1 (check 6). The short-circuiting
//! form is `.and_then()` and the eager form is `.and_eager()`:
//!
//! ```compile_fail,E0599
//! use bevy_app::{App, Update};
//! use bevy_ecs::prelude::*;
//!
//! #[derive(Resource)]
//! struct A;
//! #[derive(Resource)]
//! struct B;
//!
//! App::new().add_systems(
//!     Update,
//!     (|| {}).run_if(resource_exists::<A>.and(resource_exists::<B>)),
//! );
//! ```
//!
//! The same code with `.and_then()` compiles:
//!
//! ```
//! use bevy_app::{App, Update};
//! use bevy_ecs::prelude::*;
//!
//! #[derive(Resource)]
//! struct A;
//! #[derive(Resource)]
//! struct B;
//!
//! App::new().add_systems(
//!     Update,
//!     (|| {}).run_if(resource_exists::<A>.and_then(resource_exists::<B>)),
//! );
//! ```

/// Output helpers shared by all checks: an ordered event trace, a `log` sink that captures
/// Bevy's warnings, PASS/FAIL/RESULT printing, and a child-process runner for scenarios
/// that panic or hang.
pub mod support {
    use std::fmt::Display;
    use std::io::Read;
    use std::process::{Command, Stdio};
    use std::sync::Mutex;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::{Duration, Instant};

    static TRACE: Mutex<Vec<String>> = Mutex::new(Vec::new());
    static LIVE_TRACE: AtomicBool = AtomicBool::new(false);
    static LOGS: Mutex<Vec<String>> = Mutex::new(Vec::new());

    /// Records one event (a hook, a plugin method, a system run) in order of occurrence.
    /// In a child process the event is also printed at once, so the parent sees how far
    /// the child got before a panic.
    pub fn trace(event: impl Into<String>) {
        let event = event.into();
        if LIVE_TRACE.load(Ordering::Relaxed) {
            println!("TRACE {event}");
        }
        TRACE.lock().unwrap().push(event);
    }

    /// Returns the events recorded since the last call and clears the trace.
    pub fn take_trace() -> Vec<String> {
        std::mem::take(&mut *TRACE.lock().unwrap())
    }

    /// Prints a trace under a label, one indented line per event.
    pub fn print_trace(label: &str, events: &[String]) {
        println!("  {label}:");
        for event in events {
            println!("    | {event}");
        }
    }

    /// Makes `trace` print events immediately (used in child processes).
    pub fn set_live_trace(on: bool) {
        LIVE_TRACE.store(on, Ordering::Relaxed);
    }

    /// Captures `log` records at warn level and above. Bevy reports non-fatal problems
    /// (replaced plugins, errors routed to the `warn` handler, invalid relationships)
    /// through the `log` crate, and nothing prints them unless a logger is installed.
    struct CaptureLogger;

    impl log::Log for CaptureLogger {
        fn enabled(&self, metadata: &log::Metadata) -> bool {
            metadata.level() <= log::Level::Warn
        }

        fn log(&self, record: &log::Record) {
            if self.enabled(record.metadata()) {
                let line = format!("{} {}: {}", record.level(), record.target(), record.args());
                let line = line.trim_end().to_string();
                println!("    LOG {}", line.replace('\n', "\n        "));
                LOGS.lock().unwrap().push(line);
            }
        }

        fn flush(&self) {}
    }

    static LOGGER: CaptureLogger = CaptureLogger;

    /// Installs the capturing logger. Safe to call more than once.
    pub fn init_logger() {
        if log::set_logger(&LOGGER).is_ok() {
            log::set_max_level(log::LevelFilter::Warn);
        }
    }

    /// Returns the log lines captured since the last call and clears them.
    pub fn take_logs() -> Vec<String> {
        std::mem::take(&mut *LOGS.lock().unwrap())
    }

    /// Prints `PASS <id>: <detail>` or `FAIL <id>: <detail>` and returns `ok`.
    pub fn check(id: &str, ok: bool, detail: impl Display) -> bool {
        println!("{} {id}: {detail}", if ok { "PASS" } else { "FAIL" });
        ok
    }

    /// Prints `RESULT <id>: <detail>` for observations that are recorded, not asserted.
    pub fn result(id: &str, detail: impl Display) {
        println!("RESULT {id}: {detail}");
    }

    /// Prints a section header for one check.
    pub fn header(title: &str) {
        println!();
        println!("== {title} ==");
    }

    /// Outcome of a scenario run in a child process.
    pub struct ChildRun {
        pub exit_code: Option<i32>,
        pub timed_out: bool,
        pub stdout: String,
        pub stderr: String,
    }

    impl ChildRun {
        /// The first line of the panic message printed by the default panic hook, if the
        /// child panicked. The full message is in `stderr` (and printed by `print`).
        pub fn panic_headline(&self) -> Option<String> {
            let mut lines = self.stderr.lines();
            lines.by_ref().find(|line| line.contains(" panicked at "))?;
            lines.next().map(str::to_string)
        }

        /// The `TRACE` lines the child printed before it ended.
        pub fn trace_lines(&self) -> Vec<&str> {
            self.stdout
                .lines()
                .filter_map(|line| line.strip_prefix("TRACE "))
                .collect()
        }

        /// The `LOG` lines the child printed before it ended.
        pub fn log_lines(&self) -> Vec<&str> {
            self.stdout
                .lines()
                .filter_map(|line| line.trim_start().strip_prefix("LOG "))
                .collect()
        }

        /// A one-line description: exit code or timeout.
        pub fn status(&self) -> String {
            if self.timed_out {
                "still running at timeout, killed".to_string()
            } else {
                match self.exit_code {
                    Some(code) => format!("exit code {code}"),
                    None => "terminated without exit code".to_string(),
                }
            }
        }

        /// Prints the child's trace, log lines and stderr, indented.
        pub fn print(&self, label: &str) {
            println!("  {label} (child process, {}):", self.status());
            for line in self.trace_lines() {
                println!("    | {line}");
            }
            for line in self.log_lines() {
                println!("    | LOG {line}");
            }
            for line in self.stderr.lines().filter(|l| !l.trim().is_empty()) {
                println!("    ! {line}");
            }
        }
    }

    /// Runs `<this exe> scenario <name>` and collects its output. The child is killed when
    /// it runs longer than `timeout`. Backtrace variables are removed so the panic output
    /// is the same on every machine.
    pub fn run_scenario(name: &str, timeout: Duration) -> ChildRun {
        let exe = std::env::current_exe().expect("current exe path");
        let mut child = Command::new(exe)
            .args(["scenario", name])
            .env_remove("RUST_BACKTRACE")
            .env_remove("RUST_LIB_BACKTRACE")
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn scenario child");

        // Drain both pipes on threads so a chatty child cannot block on a full pipe.
        let mut out_pipe = child.stdout.take().unwrap();
        let mut err_pipe = child.stderr.take().unwrap();
        let out_reader = std::thread::spawn(move || {
            let mut text = String::new();
            let _ = out_pipe.read_to_string(&mut text);
            text
        });
        let err_reader = std::thread::spawn(move || {
            let mut text = String::new();
            let _ = err_pipe.read_to_string(&mut text);
            text
        });

        let started = Instant::now();
        let mut timed_out = false;
        let status = loop {
            if let Some(status) = child.try_wait().expect("poll child") {
                break status;
            }
            if started.elapsed() > timeout {
                timed_out = true;
                let _ = child.kill();
                break child.wait().expect("wait for killed child");
            }
            std::thread::sleep(Duration::from_millis(10));
        };

        ChildRun {
            exit_code: status.code(),
            timed_out,
            stdout: out_reader.join().unwrap(),
            stderr: err_reader.join().unwrap(),
        }
    }

    /// Default timeout for scenarios that are expected to finish.
    pub const SCENARIO_TIMEOUT: Duration = Duration::from_secs(20);
}
