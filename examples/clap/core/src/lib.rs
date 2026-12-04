//! The base crate of `tool`: the command tree, one run of the tool, and the events of a run.
//!
//! It knows no feature crate. Features reach it in two places, both types of this crate that
//! are created through the `di` registry:
//!
//! - [`Cli`], created once per process. Feature crates patch it: they add subcommands with
//!   their handlers, global flags and output formats. It holds a `clap::Command`.
//! - [`Invocation`], created once per run of a command. Feature crates attach per-run state to
//!   it and hook its events: [`Started`], [`Effect`], [`Render`] and [`Finished`]. Their state
//!   is dropped when the run ends, before the invocation.
//!
//! [`run`] is the whole life of an invocation: parse, load the configuration, create, emit
//! `Started`, dispatch to the handler of the subcommand, emit `Finished`, drop. A feature whose
//! per-run state cannot be built, because its part of the configuration is wrong, fails the
//! create, and the run ends before `Started`.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fmt;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use clap::{Arg, ArgMatches, Command, value_parser};
use di::{Cx, EventMut, Scope};

/// What a subcommand does. A plain function: the handler gets the invocation's scope, so it can
/// emit events on it and find the state that features attached to it, and the top-level matches
/// of the parse, from which `clap::FromArgMatches` builds the feature's own argument types.
pub type Handler = fn(&mut Scope<Invocation>, Cx<'_>, &ArgMatches) -> Result<(), CmdError>;

/// The command tree under construction, and what runs each subcommand.
///
/// Feature crates patch it through the registry; the tool's main crate creates it once with
/// [`cli`].
pub struct Cli {
    command: Command,
    handlers: Vec<(String, Handler)>,
    formats: Vec<&'static str>,
}

impl Cli {
    fn new(name: &'static str) -> Cli {
        let command = Command::new(name)
            .about("Deploys things; every command comes from a feature crate")
            .subcommand_required(true)
            .arg_required_else_help(true)
            .arg(
                Arg::new("config")
                    .long("config")
                    .global(true)
                    .value_name("PATH")
                    .value_parser(value_parser!(PathBuf))
                    .help("A configuration file of `section.key = value` lines"),
            );
        Cli {
            command,
            handlers: Vec::new(),
            formats: Vec::new(),
        }
    }

    /// Adds `sub` and runs `handler` when it is chosen.
    pub fn subcommand(&mut self, sub: Command, handler: Handler) {
        self.handlers.push((sub.get_name().to_string(), handler));
        self.edit(|command| command.subcommand(sub));
    }

    /// Adds every subcommand of the derived enum `S`, all run by `handler`, which builds `S`
    /// with `S::from_arg_matches`.
    pub fn subcommands<S: clap::Subcommand>(&mut self, handler: Handler) {
        let before = self.subcommand_names();
        self.edit(S::augment_subcommands);
        let added: Vec<String> = self
            .subcommand_names()
            .into_iter()
            .filter(|name| !before.contains(name))
            .collect();
        self.handlers
            .extend(added.into_iter().map(|name| (name, handler)));
    }

    /// Adds a flag that every subcommand accepts.
    pub fn global(&mut self, arg: Arg) {
        self.edit(|command| command.arg(arg.global(true)));
    }

    /// Adds the arguments of the derived struct `A` to the top level. Arguments marked
    /// `global = true` are accepted by every subcommand.
    pub fn args<A: clap::Args>(&mut self) {
        self.edit(A::augment_args);
    }

    /// Makes `--format <name>` accept `name`. A format renders records; see [`Render`].
    pub fn format(&mut self, name: &'static str) {
        self.formats.push(name);
    }

    /// The command as it stands, for a feature that wants to look before it adds.
    pub fn command(&self) -> &Command {
        &self.command
    }

    fn edit(&mut self, change: impl FnOnce(Command) -> Command) {
        self.command = change(std::mem::take(&mut self.command));
    }

    fn subcommand_names(&self) -> Vec<String> {
        self.command
            .get_subcommands()
            .map(|sub| sub.get_name().to_string())
            .collect()
    }

    fn handler(&self, name: &str) -> Option<Handler> {
        self.handlers
            .iter()
            .find(|(known, _)| known == name)
            .map(|(_, handler)| *handler)
    }
}

/// Creates the command tree with everything the registered features add to it.
///
/// The `--format` flag is added after the features ran, because its possible values are the
/// formats they registered.
pub fn cli(cx: Cx<'_>, name: &'static str) -> Scope<Cli> {
    let mut cli = cx.create(Cli::new(name));
    let mut formats = vec!["text"];
    formats.extend(cli.formats.iter().copied());
    cli.edit(|command| {
        command.arg(
            Arg::new("format")
                .long("format")
                .global(true)
                .value_name("FORMAT")
                .default_value("text")
                .value_parser(formats)
                .help("How records are printed"),
        )
    });
    cli
}

/// `section.key = value` lines, read before the invocation is created. Each feature parses its
/// own keys.
#[derive(Debug, Default)]
pub struct Config {
    values: BTreeMap<String, String>,
}

impl Config {
    pub fn parse(text: &str) -> Result<Config, String> {
        let mut values = BTreeMap::new();
        for (number, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                return Err(format!("line {}: expected `key = value`", number + 1));
            };
            values.insert(key.trim().to_string(), value.trim().to_string());
        }
        Ok(Config { values })
    }

    pub fn load(path: &Path) -> Result<Config, String> {
        let text = std::fs::read_to_string(path)
            .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
        Config::parse(&text).map_err(|error| format!("{}: {error}", path.display()))
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.values.get(key).map(String::as_str)
    }

    /// The boolean at `key`: `None` if absent, an error if it is not `true` or `false`.
    pub fn flag(&self, key: &str) -> Result<Option<bool>, ConfigError> {
        match self.get(key) {
            None => Ok(None),
            Some("true") => Ok(Some(true)),
            Some("false") => Ok(Some(false)),
            Some(other) => Err(ConfigError(format!(
                "{key}: expected `true` or `false`, found `{other}`"
            ))),
        }
    }
}

/// A value of the configuration that a feature cannot use. The constructor of the feature's
/// per-run state returns it, which fails the create of the invocation.
#[derive(Debug)]
pub struct ConfigError(pub String);

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ConfigError {}

/// Where a run writes. Owned, because a parent type cannot borrow: the main crate passes
/// standard output, a test passes a buffer it keeps a handle to.
pub struct Console {
    pub out: Box<dyn Write>,
    pub err: Box<dyn Write>,
}

impl Console {
    pub fn stdio() -> Console {
        Console {
            out: Box::new(io::stdout()),
            err: Box::new(io::stderr()),
        }
    }
}

/// One run of one subcommand. Plain data; what features keep per run rides along in its scope.
pub struct Invocation {
    /// The name of the chosen subcommand.
    pub command: String,
    /// The top-level matches, global flags included.
    pub matches: ArgMatches,
    pub config: Config,
    pub out: Box<dyn Write>,
    /// Where errors go. [`run`] hands the console's error stream to the invocation once the
    /// invocation is created; constructors find a sink here.
    pub err: Box<dyn Write>,
}

impl Invocation {
    /// The value of `--format`.
    pub fn format(&self) -> &str {
        self.matches
            .get_one::<String>("format")
            .map_or("text", String::as_str)
    }
}

/// Emitted after the invocation is created and before the handler runs. A hook that sets
/// `veto` keeps the handler from running; the hooks after it still run.
pub enum Started {}

impl EventMut for Started {
    type Parent = Invocation;
    type Args<'a> = StartedArgs;
}

#[non_exhaustive]
pub struct StartedArgs {
    pub veto: Option<String>,
}

/// Emitted by a handler before it changes anything outside the process. A hook that sets
/// `skip` keeps the change from happening.
pub enum Effect {}

impl EventMut for Effect {
    type Parent = Invocation;
    type Args<'a> = EffectArgs<'a>;
}

#[non_exhaustive]
pub struct EffectArgs<'a> {
    /// What would be done, as a phrase: `upload app-1.0.tar to prod`.
    pub action: &'a str,
    pub skip: bool,
}

/// Emitted for every record a handler prints. A hook that writes the record sets `written`;
/// if none does, the record is printed as `key: value` lines.
pub enum Render {}

impl EventMut for Render {
    type Parent = Invocation;
    type Args<'a> = RenderArgs<'a>;
}

#[non_exhaustive]
pub struct RenderArgs<'a> {
    pub record: &'a Record,
    pub written: bool,
}

/// Emitted after the handler returned, or after a veto, with the outcome.
pub enum Finished {}

impl EventMut for Finished {
    type Parent = Invocation;
    type Args<'a> = FinishedArgs<'a>;
}

#[non_exhaustive]
pub struct FinishedArgs<'a> {
    pub outcome: &'a Result<(), CmdError>,
}

/// Structured output of a command: fields in order.
#[derive(Debug, Default)]
pub struct Record {
    pub fields: Vec<(&'static str, String)>,
}

impl Record {
    pub fn field(mut self, name: &'static str, value: impl Into<String>) -> Record {
        self.fields.push((name, value.into()));
        self
    }
}

/// Why a command did not succeed.
#[derive(Debug)]
pub enum CmdError {
    Vetoed(String),
    Failed(String),
}

impl fmt::Display for CmdError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CmdError::Vetoed(reason) => write!(f, "vetoed: {reason}"),
            CmdError::Failed(reason) => f.write_str(reason),
        }
    }
}

impl From<io::Error> for CmdError {
    fn from(error: io::Error) -> CmdError {
        CmdError::Failed(error.to_string())
    }
}

impl From<clap::Error> for CmdError {
    fn from(error: clap::Error) -> CmdError {
        CmdError::Failed(error.to_string())
    }
}

/// What a handler does through the invocation, where features take part.
pub trait InvocationOps {
    /// Asks the features whether `action` is to happen. `true`: do it.
    fn effect(&mut self, cx: Cx<'_>, action: &str) -> bool;

    /// Prints `record` in the chosen format.
    fn report(&mut self, cx: Cx<'_>, record: &Record) -> io::Result<()>;
}

impl InvocationOps for Scope<Invocation> {
    fn effect(&mut self, cx: Cx<'_>, action: &str) -> bool {
        let mut effect = EffectArgs {
            action,
            skip: false,
        };
        cx.emit_mut::<Effect>(self, &mut effect);
        !effect.skip
    }

    fn report(&mut self, cx: Cx<'_>, record: &Record) -> io::Result<()> {
        let mut render = RenderArgs {
            record,
            written: false,
        };
        cx.emit_mut::<Render>(self, &mut render);
        if !render.written {
            for (name, value) in &record.fields {
                writeln!(self.out, "{name}: {value}")?;
            }
        }
        Ok(())
    }
}

/// Runs the tool once on `args` (the first being the program name) and returns the exit code.
///
/// Parse errors and `--help` are clap's: printed as clap renders them, with clap's exit code.
/// A configuration that cannot be read, or a feature whose constructor fails while the
/// invocation is created, exit with 2 before `Started`. A failed or vetoed command exits with 1.
pub fn run<I, T>(cx: Cx<'_>, cli: &Scope<Cli>, args: I, console: Console) -> u8
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    let Console { mut out, mut err } = console;
    let matches = match cli.command.clone().try_get_matches_from(args) {
        Ok(matches) => matches,
        Err(error) => {
            let to = if error.use_stderr() {
                &mut err
            } else {
                &mut out
            };
            let _ = write!(to, "{}", error.render());
            return u8::try_from(error.exit_code()).unwrap_or(2);
        }
    };
    let config = match matches
        .get_one::<PathBuf>("config")
        .map(|path| Config::load(path))
    {
        None => Config::default(),
        Some(Ok(config)) => config,
        Some(Err(error)) => {
            let _ = writeln!(err, "error: {error}");
            return 2;
        }
    };
    let (name, _) = matches.subcommand().expect("a subcommand is required");
    let command = name.to_string();
    let handler = cli
        .handler(name)
        .expect("every subcommand is added with its handler");

    let invocation = Invocation {
        command,
        matches: matches.clone(),
        config,
        out,
        err: Box::new(io::sink()),
    };
    // A failed create drops the invocation, so the error stream stays here until it succeeded.
    let mut invocation = match cx.try_create(invocation) {
        Ok(invocation) => invocation,
        Err(failed) => {
            // What the feature's constructor failed with, without where it was registered.
            let reason = std::error::Error::source(&failed)
                .map_or_else(|| failed.to_string(), ToString::to_string);
            let _ = writeln!(err, "error: {reason}");
            return 2;
        }
    };
    invocation.err = err;

    let mut started = StartedArgs { veto: None };
    cx.emit_mut::<Started>(&mut invocation, &mut started);
    let outcome = match started.veto {
        Some(reason) => Err(CmdError::Vetoed(reason)),
        None => handler(&mut invocation, cx, &matches),
    };
    cx.emit_mut::<Finished>(&mut invocation, &mut FinishedArgs { outcome: &outcome });
    let code = match &outcome {
        Ok(()) => 0,
        Err(error) => {
            let _ = writeln!(invocation.err, "error: {error}");
            1
        }
    };
    let _ = invocation.out.flush();
    code
    // The invocation's scope is dropped here: the features' state first, newest first.
}
