//! `--dry-run`: every effect a command announces is skipped and printed instead, and the run
//! ends with how many were skipped.
//!
//! The flag is a derived `clap::Args` struct, added to the command tree by a patch of `Cli` and
//! read back from the matches by the constructor of the per-run state.

use std::io::Write;

use clap::FromArgMatches;
use tool_core::{Cli, Effect, Finished, Invocation};

#[derive(clap::Args, Debug)]
pub struct DryRunArgs {
    /// Print what would change instead of changing it
    #[arg(long, global = true)]
    pub dry_run: bool,
}

/// The per-run state: whether this run is dry, and what it skipped.
pub struct DryRun {
    pub active: bool,
    pub skipped: u32,
}

/// Adds `--dry-run` and gives every invocation a [`DryRun`].
pub struct DryRunPlugin;

impl di::Plugin for DryRunPlugin {
    fn register(self, builder: &mut di::Builder) {
        builder.attach(|_, cli: &mut Cli| cli.args::<DryRunArgs>());
        builder
            .attach(|_, invocation: &mut Invocation| {
                // The matches come from the command tree this crate patched, so the flag is
                // there.
                let args = DryRunArgs::from_arg_matches(&invocation.matches)
                    .expect("--dry-run is added by this crate");
                DryRun {
                    active: args.dry_run,
                    skipped: 0,
                }
            })
            .on_mut::<Effect>(|_, invocation, dry, effect| {
                if dry.active && !effect.skip {
                    effect.skip = true;
                    dry.skipped += 1;
                    let _ = writeln!(invocation.out, "[dry-run] would {}", effect.action);
                }
            })
            .on_mut::<Finished>(|_, invocation, dry, _| {
                if dry.active {
                    let _ = writeln!(
                        invocation.out,
                        "[dry-run] {} action(s) skipped",
                        dry.skipped
                    );
                }
            });
    }
}
