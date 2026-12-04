//! `deploy` and `status`: package the app into the invocation's scratch directory and roll it
//! out to a target, or show what runs on a target.
//!
//! The subcommands are a derived `clap::Subcommand` enum, added to the command tree by a patch
//! of `Cli` and built back from the matches by the handler. Uploading and restarting are
//! effects, so features such as dry-run decide whether they happen.
//!
//! Configuration: `deploy.target` is the target when none is given; `deploy.frozen = true`
//! vetoes every `deploy`. Another value of `deploy.frozen` fails the run before it starts.
//!
//! The crate defines an event of its own on the base crate's `Invocation`: [`Deployed`], which
//! other features hook without the base crate knowing it.

use std::io::Write;

use clap::FromArgMatches;
use di::{Cx, EventMut, Scope};
use feat_scratch::ScratchPlugin;
use tool_core::{Cli, CmdError, ConfigError, Invocation, InvocationOps, Record, Started};

#[derive(clap::Subcommand, Debug)]
pub enum DeployCmd {
    /// Package the app and roll it out to a target
    Deploy(DeployArgs),
    /// Show what runs on a target
    Status {
        /// The target (default: `deploy.target` from the configuration)
        target: Option<String>,
    },
}

#[derive(clap::Args, Debug)]
pub struct DeployArgs {
    /// The target (default: `deploy.target` from the configuration)
    pub target: Option<String>,
    /// The version to package
    #[arg(long, default_value = "1.0.0")]
    pub version: String,
}

/// Emitted after a deploy restarted its target. Not emitted by a dry run, whose restart is
/// skipped.
pub enum Deployed {}

impl EventMut for Deployed {
    type Parent = Invocation;
    type Args<'a> = DeployedArgs<'a>;
}

#[non_exhaustive]
pub struct DeployedArgs<'a> {
    pub target: &'a str,
    pub version: &'a str,
}

/// This crate's part of the configuration, parsed once per run.
#[derive(Debug, Default)]
pub struct DeployConfig {
    pub target: Option<String>,
    pub frozen: bool,
}

impl DeployConfig {
    fn target(&self, given: Option<String>) -> Result<String, CmdError> {
        given.or_else(|| self.target.clone()).ok_or_else(|| {
            CmdError::Failed("no target given and no `deploy.target` configured".to_string())
        })
    }
}

/// Adds `deploy` and `status`, and gives every invocation a [`DeployConfig`]. Adds
/// [`ScratchPlugin`], which a deploy packages into, unless the app disabled it.
pub struct DeployPlugin;

impl di::Plugin for DeployPlugin {
    fn register(self, builder: &mut di::Builder) {
        builder.add(ScratchPlugin);
        builder.attach(|_, cli: &mut Cli| cli.subcommands::<DeployCmd>(run));
        builder
            .try_attach(|_, invocation: &mut Invocation| {
                let frozen = invocation.config.flag("deploy.frozen")?;
                Ok::<_, ConfigError>(DeployConfig {
                    target: invocation.config.get("deploy.target").map(str::to_string),
                    frozen: frozen.unwrap_or(false),
                })
            })
            .on_mut::<Started>(|_, invocation, config, started| {
                if config.frozen && invocation.command == "deploy" && started.veto.is_none() {
                    started.veto = Some("deploys are frozen (`deploy.frozen = true`)".to_string());
                }
            });
    }
}

fn run(
    invocation: &mut Scope<Invocation>,
    cx: Cx<'_>,
    matches: &clap::ArgMatches,
) -> Result<(), CmdError> {
    let config = Scope::child::<DeployConfig>(invocation).expect("attached by this crate");
    match DeployCmd::from_arg_matches(matches)? {
        DeployCmd::Deploy(args) => {
            let target = config.target(args.target)?;
            let artifact = format!("app-{}.tar", args.version);

            // Another feature's per-run state, found by its type. It is missing only where the
            // app disabled the scratch plugin.
            let scratch = feat_scratch::of(invocation)
                .ok_or_else(|| CmdError::Failed("deploy needs the scratch feature".to_string()))?;
            let path = scratch.dir()?.join(&artifact);
            std::fs::write(&path, args.version.as_bytes())?;
            writeln!(invocation.out, "packaged {}", path.display())?;

            if invocation.effect(cx, &format!("upload {artifact} to {target}")) {
                writeln!(invocation.out, "uploaded {artifact} to {target}")?;
            }
            if invocation.effect(cx, &format!("restart {target}")) {
                writeln!(invocation.out, "restarted {target}")?;
                let mut deployed = DeployedArgs {
                    target: &target,
                    version: &args.version,
                };
                cx.emit_mut::<Deployed>(invocation, &mut deployed);
            }
            Ok(())
        }
        DeployCmd::Status { target } => {
            let target = config.target(target)?;
            let record = Record::default()
                .field("target", target)
                .field("version", "1.0.0")
                .field("healthy", "yes");
            invocation.report(cx, &record)?;
            Ok(())
        }
    }
}
