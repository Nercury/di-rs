//! Telemetry: one event per run with the command, its outcome and how long it took. The events
//! go to a [`Sink`] that the main crate passes in and flushes when it likes.
//!
//! A run is timed by a [`Span`], the per-run state: started by `Started`, closed by `Finished`.
//! A run that never reaches `Finished` (its command panicked) is reported as `aborted` by the
//! span's destructor, which is the only code of this crate that runs then.
//!
//! Turned off per run with `--no-telemetry`, and for every run with `telemetry.enabled = false`
//! in the configuration. Another value of `telemetry.enabled` fails the run before it starts.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use clap::{Arg, ArgAction};
use tool_core::{Cli, CmdError, ConfigError, Finished, Invocation, Started};

/// One run, as telemetry reports it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Event {
    pub command: String,
    /// `ok`, `failed`, `vetoed` or `aborted`.
    pub outcome: &'static str,
    pub took: Duration,
}

/// Where events go. The registered closures capture it, and a registry shares its closures
/// with every thread, so it is an `Arc` with a lock even in a tool that has one thread.
#[derive(Clone, Default)]
pub struct Sink(Arc<Mutex<Vec<Event>>>);

impl Sink {
    fn push(&self, event: Event) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(event);
    }

    /// Removes and returns the events so far.
    pub fn take(&self) -> Vec<Event> {
        std::mem::take(&mut *self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

/// The per-run state.
pub struct Span {
    command: String,
    started: Option<Instant>,
    finished: bool,
    sink: Sink,
}

impl Drop for Span {
    fn drop(&mut self) {
        // No parent and no event here: what the span reports, it reports to what it holds.
        if let (Some(started), false) = (self.started, self.finished) {
            self.sink.push(Event {
                command: std::mem::take(&mut self.command),
                outcome: "aborted",
                took: started.elapsed(),
            });
        }
    }
}

/// Adds `--no-telemetry` and times every run; `sink` receives the events.
pub struct TelemetryPlugin {
    pub sink: Sink,
}

impl di::Plugin for TelemetryPlugin {
    fn register(self, builder: &mut di::Builder) {
        let TelemetryPlugin { sink } = self;
        builder.attach(|_, cli: &mut Cli| {
            cli.global(
                Arg::new("no-telemetry")
                    .long("no-telemetry")
                    .action(ArgAction::SetTrue)
                    .help("Send no telemetry for this run"),
            );
        });
        builder
            .try_attach(move |_, invocation: &mut Invocation| {
                let enabled = invocation.config.flag("telemetry.enabled")?.unwrap_or(true);
                // A run without telemetry has no span: the child is an `Option`.
                let wanted = enabled && !invocation.matches.get_flag("no-telemetry");
                Ok::<_, ConfigError>(wanted.then(|| Span {
                    command: invocation.command.clone(),
                    started: None,
                    finished: false,
                    sink: sink.clone(),
                }))
            })
            .on_mut::<Started>(|_, _, span, _| {
                if let Some(span) = span {
                    span.started = Some(Instant::now());
                }
            })
            .on_mut::<Finished>(|_, _, span, finished| {
                let Some(span) = span else { return };
                span.finished = true;
                let outcome = match finished.outcome {
                    Ok(()) => "ok",
                    Err(CmdError::Vetoed(_)) => "vetoed",
                    Err(CmdError::Failed(_)) => "failed",
                };
                let took = span
                    .started
                    .map_or(Duration::ZERO, |started| started.elapsed());
                span.sink.push(Event {
                    command: span.command.clone(),
                    outcome,
                    took,
                });
            });
    }
}
