//! `tool`: a command-line tool whose commands, global flags, output formats and per-run
//! behaviour come from feature crates that its base crate does not know. It is built on clap
//! for parsing and on `di` for putting the features together.
//!
//! The crates of this workspace:
//!
//! - `tool-core` (directory `core`) is the base crate. It defines the command tree [`Cli`], one
//!   run [`Invocation`], the events of a run (`Started`, `Effect`, `Render`, `Finished`) and
//!   the loop that parses, creates the invocation, dispatches and drops.
//! - `feat-deploy` adds the subcommands `deploy` and `status` (a derived `clap::Subcommand`
//!   enum), parses its configuration keys per run and vetoes `deploy` while deploys are frozen.
//! - `feat-scratch` gives every run a scratch directory that is removed when the run ends,
//!   also when its command fails or panics. `feat-deploy` packages into it and adds it.
//! - `feat-dry-run` adds the global `--dry-run` flag (a derived `clap::Args` struct) and skips
//!   every effect a command announces.
//! - `feat-telemetry` adds `--no-telemetry`, times each run between `Started` and `Finished`
//!   and reports to a sink; a run whose command panicked is reported as `aborted`.
//! - `feat-json` adds `json` to the values of `--format` and renders records as JSON.
//! - `tool` (this crate) is the main crate: the only one that names every feature. It runs
//!   their registrations, locks the registry, builds the command tree once and runs it.
//! - `plain-tool` (directory `plain`) is the same tool without `di`, for comparison.
//!
//! What a feature crate contributes goes through two registrations on the same `di::Builder`:
//! a patch of `Cli` (subcommands, flags, formats), and a mod of `Invocation` whose child is the
//! feature's state for one run, with hooks on the events of the run. Each feature exports one
//! plugin type, and the main crate adds them in the order in which they are to run. A feature
//! whose configuration keys are wrong fails the create of the invocation (`try_attach`), and
//! the run exits with 2 before it starts.
//!
//! Run it from the directory of this workspace (`examples/clap`):
//!
//! ```text
//! cargo +stable run -p tool -- --help
//! cargo +stable run -p tool -- deploy prod --version 2.1.0
//! cargo +stable run -p tool -- deploy prod --dry-run
//! cargo +stable run -p tool -- status prod --format json
//! cargo +stable run -p tool -- --no-telemetry status prod
//! cargo +stable test
//! ```
//!
//! Telemetry events are printed to standard error after the run.
//!
//! [`Cli`]: tool_core::Cli
//! [`Invocation`]: tool_core::Invocation

use std::ffi::OsString;

use di::{Builder, Registry, Scope};
use feat_deploy::DeployPlugin;
use feat_dry_run::DryRunPlugin;
use feat_json::JsonPlugin;
use feat_scratch::ScratchPlugin;
use feat_telemetry::{Sink, TelemetryPlugin};
use tool_core::{Cli, Console};

/// Adds every feature, in the order in which their patches and hooks are to run. Dry-run comes
/// before the features whose effects it is to see; the order of hooks of one event is this
/// order.
pub fn register_all(builder: &mut Builder, telemetry: &Sink) {
    builder.add(ScratchPlugin);
    builder.add(TelemetryPlugin {
        sink: telemetry.clone(),
    });
    builder.add(DryRunPlugin);
    builder.add(JsonPlugin);
    builder.add(DeployPlugin);
}

/// The tool: the locked registry, the command tree built through it, and the telemetry sink.
///
/// It holds a scope, so it stays on the thread that built it.
pub struct App {
    registry: Registry,
    cli: Scope<Cli>,
    telemetry: Sink,
}

impl App {
    pub fn new() -> App {
        App::with(|_| {})
    }

    /// The tool with every feature, and then what `more` registers: for a test that plays a
    /// feature crate of its own.
    pub fn with(more: impl FnOnce(&mut Builder)) -> App {
        let telemetry = Sink::default();
        let mut builder = Builder::new();
        register_all(&mut builder, &telemetry);
        more(&mut builder);
        let registry = builder.build();
        let cli = tool_core::cli(registry.cx(), "tool");
        App {
            registry,
            cli,
            telemetry,
        }
    }

    /// Runs the tool once; `args` starts with the program name. Returns the exit code.
    pub fn run<I, T>(&self, args: I, console: Console) -> u8
    where
        I: IntoIterator<Item = T>,
        T: Into<OsString> + Clone,
    {
        tool_core::run(self.registry.cx(), &self.cli, args, console)
    }

    pub fn telemetry(&self) -> &Sink {
        &self.telemetry
    }
}

impl Default for App {
    fn default() -> App {
        App::new()
    }
}
