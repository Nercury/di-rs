//! The tool of the `tool` crate written without `di`: the same commands, flags, formats,
//! configuration keys and output, in one file. Each module stands for one crate of the `di`
//! version.
//!
//! The base crate defines two traits instead of registering through a builder:
//!
//! - [`Feature`](core::Feature), one value per feature crate, kept in a `Vec` by the main crate:
//!   it adds to the command tree and starts the feature's state for one run.
//! - [`RunHooks`](core::RunHooks), that state: one boxed trait object per feature and run, with a
//!   default method for every event the base crate knows.
//!
//! `cargo +stable test -p plain-tool` runs the same scenarios as the tests of `tool`.

pub mod core {
    use std::any::Any;
    use std::collections::BTreeMap;
    use std::ffi::OsString;
    use std::fmt;
    use std::io::{self, Write};
    use std::path::{Path, PathBuf};
    use std::rc::Rc;

    use clap::{Arg, ArgMatches, Command, value_parser};

    /// What a subcommand does. A closure, so that a feature can hand its handler what the main
    /// crate passed to the feature.
    pub type Handler = Rc<dyn Fn(&mut Run, &ArgMatches) -> Result<(), CmdError>>;

    pub struct Cli {
        command: Command,
        handlers: Vec<(String, Handler)>,
        formats: Vec<&'static str>,
    }

    impl Cli {
        pub fn subcommands<S: clap::Subcommand>(&mut self, handler: Handler) {
            let names = |command: &Command| -> Vec<String> {
                command
                    .get_subcommands()
                    .map(|sub| sub.get_name().to_string())
                    .collect()
            };
            let before = names(&self.command);
            self.command = S::augment_subcommands(std::mem::take(&mut self.command));
            for name in names(&self.command)
                .into_iter()
                .filter(|name| !before.contains(name))
            {
                self.handlers.push((name, handler.clone()));
            }
        }

        pub fn subcommand(&mut self, sub: Command, handler: Handler) {
            self.handlers.push((sub.get_name().to_string(), handler));
            self.command = std::mem::take(&mut self.command).subcommand(sub);
        }

        pub fn global(&mut self, arg: Arg) {
            self.command = std::mem::take(&mut self.command).arg(arg.global(true));
        }

        pub fn args<A: clap::Args>(&mut self) {
            self.command = A::augment_args(std::mem::take(&mut self.command));
        }

        pub fn format(&mut self, name: &'static str) {
            self.formats.push(name);
        }

        pub fn command(&self) -> &Command {
            &self.command
        }
    }

    /// A feature crate's entry point. Both methods have defaults, so the base crate can add a
    /// method without breaking feature crates.
    pub trait Feature {
        fn augment(&self, _cli: &mut Cli) {}

        /// The feature's state for one run, if it keeps any. An error stops the run before
        /// `started`; the states begun before it are dropped.
        fn begin(&self, _invocation: &Invocation) -> Result<Option<Box<dyn RunHooks>>, String> {
            Ok(None)
        }
    }

    /// A feature's state for one run. The events are the methods: an event that the base crate
    /// does not define has no method here.
    pub trait RunHooks: Any {
        fn started(&mut self, _invocation: &mut Invocation, _veto: &mut Option<String>) {}
        fn effect(&mut self, _invocation: &mut Invocation, _effect: &mut EffectArgs<'_>) {}
        fn render(&mut self, _invocation: &mut Invocation, _render: &mut RenderArgs<'_>) {}
        fn finished(&mut self, _invocation: &mut Invocation, _outcome: &Result<(), CmdError>) {}
    }

    pub fn cli(name: &'static str, features: &[Box<dyn Feature>]) -> Cli {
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
        let mut cli = Cli {
            command,
            handlers: Vec::new(),
            formats: Vec::new(),
        };
        for feature in features {
            feature.augment(&mut cli);
        }
        let mut formats = vec!["text"];
        formats.extend(cli.formats.iter().copied());
        cli.command = std::mem::take(&mut cli.command).arg(
            Arg::new("format")
                .long("format")
                .global(true)
                .value_name("FORMAT")
                .default_value("text")
                .value_parser(formats)
                .help("How records are printed"),
        );
        cli
    }

    #[derive(Debug, Default)]
    pub struct Config {
        values: BTreeMap<String, String>,
    }

    impl Config {
        pub fn load(path: &Path) -> Result<Config, String> {
            let text = std::fs::read_to_string(path)
                .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
            let mut values = BTreeMap::new();
            for (number, line) in text.lines().enumerate() {
                let line = line.trim();
                if line.is_empty() || line.starts_with('#') {
                    continue;
                }
                let Some((key, value)) = line.split_once('=') else {
                    return Err(format!(
                        "{}: line {}: expected `key = value`",
                        path.display(),
                        number + 1
                    ));
                };
                values.insert(key.trim().to_string(), value.trim().to_string());
            }
            Ok(Config { values })
        }

        pub fn get(&self, key: &str) -> Option<&str> {
            self.values.get(key).map(String::as_str)
        }

        pub fn flag(&self, key: &str) -> Result<Option<bool>, String> {
            match self.get(key) {
                None => Ok(None),
                Some("true") => Ok(Some(true)),
                Some("false") => Ok(Some(false)),
                Some(other) => Err(format!(
                    "{key}: expected `true` or `false`, found `{other}`"
                )),
            }
        }
    }

    pub struct Console {
        pub out: Box<dyn Write>,
        pub err: Box<dyn Write>,
    }

    /// One run. It can borrow, since nothing requires `'static` of it; it owns its console
    /// here only to keep the two versions alike.
    pub struct Invocation {
        pub command: String,
        pub matches: ArgMatches,
        pub config: Config,
        pub out: Box<dyn Write>,
        pub err: Box<dyn Write>,
    }

    impl Invocation {
        pub fn format(&self) -> &str {
            self.matches
                .get_one::<String>("format")
                .map_or("text", String::as_str)
        }
    }

    pub struct EffectArgs<'a> {
        pub action: &'a str,
        pub skip: bool,
    }

    pub struct RenderArgs<'a> {
        pub record: &'a Record,
        pub written: bool,
    }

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

    /// One run with the state of every feature that keeps any.
    pub struct Run {
        pub invocation: Invocation,
        hooks: Vec<Box<dyn RunHooks>>,
    }

    impl Run {
        pub fn effect(&mut self, action: &str) -> bool {
            let mut effect = EffectArgs {
                action,
                skip: false,
            };
            for hooks in &mut self.hooks {
                hooks.effect(&mut self.invocation, &mut effect);
            }
            !effect.skip
        }

        pub fn report(&mut self, record: &Record) -> io::Result<()> {
            let mut render = RenderArgs {
                record,
                written: false,
            };
            for hooks in &mut self.hooks {
                hooks.render(&mut self.invocation, &mut render);
            }
            if !render.written {
                for (name, value) in &record.fields {
                    writeln!(self.invocation.out, "{name}: {value}")?;
                }
            }
            Ok(())
        }

        /// The state of type `T`, if a feature began one.
        pub fn state<T: RunHooks>(&mut self) -> Option<&mut T> {
            self.hooks
                .iter_mut()
                .find_map(|hooks| (&mut **hooks as &mut dyn Any).downcast_mut())
        }
    }

    impl Drop for Run {
        fn drop(&mut self) {
            // A `Vec` drops front to back; the states go newest first, as they were begun.
            while let Some(hooks) = self.hooks.pop() {
                drop(hooks);
            }
        }
    }

    pub fn run<I, T>(cli: &Cli, features: &[Box<dyn Feature>], args: I, console: Console) -> u8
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
        let handler = cli
            .handlers
            .iter()
            .find(|(known, _)| known == name)
            .map(|(_, handler)| handler.clone())
            .expect("every subcommand is added with its handler");
        let invocation = Invocation {
            command: name.to_string(),
            matches: matches.clone(),
            config,
            out,
            err,
        };

        let mut run = Run {
            invocation,
            hooks: Vec::new(),
        };
        let mut problems = Vec::new();
        for feature in features {
            match feature.begin(&run.invocation) {
                Ok(Some(hooks)) => run.hooks.push(hooks),
                Ok(None) => {}
                Err(problem) => problems.push(problem),
            }
        }
        if !problems.is_empty() {
            for problem in problems {
                let _ = writeln!(run.invocation.err, "error: {problem}");
            }
            return 2;
        }

        let mut veto = None;
        for hooks in &mut run.hooks {
            hooks.started(&mut run.invocation, &mut veto);
        }
        let outcome = match veto {
            Some(reason) => Err(CmdError::Vetoed(reason)),
            None => handler(&mut run, &matches),
        };
        for hooks in &mut run.hooks {
            hooks.finished(&mut run.invocation, &outcome);
        }
        let code = match &outcome {
            Ok(()) => 0,
            Err(error) => {
                let _ = writeln!(run.invocation.err, "error: {error}");
                1
            }
        };
        let _ = run.invocation.out.flush();
        code
    }
}

pub mod feat_scratch {
    use std::io;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU64, Ordering};

    use crate::core::{Feature, Invocation, Run, RunHooks};

    #[derive(Default)]
    pub struct Scratch {
        dir: Option<PathBuf>,
    }

    impl Scratch {
        pub fn dir(&mut self) -> io::Result<&Path> {
            if self.dir.is_none() {
                static NEXT: AtomicU64 = AtomicU64::new(0);
                let name = format!(
                    "plain-scratch-{}-{}",
                    std::process::id(),
                    NEXT.fetch_add(1, Ordering::Relaxed)
                );
                let dir = std::env::temp_dir().join(name);
                std::fs::create_dir_all(&dir)?;
                self.dir = Some(dir);
            }
            Ok(self.dir.as_deref().expect("made above"))
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            if let Some(dir) = &self.dir {
                let _ = std::fs::remove_dir_all(dir);
            }
        }
    }

    // The state has no event to take part in; it implements the trait for the drop and the
    // lookup alone.
    impl RunHooks for Scratch {}

    pub fn of(run: &mut Run) -> Option<&mut Scratch> {
        run.state()
    }

    pub struct ScratchFeature;

    impl Feature for ScratchFeature {
        fn begin(&self, _: &Invocation) -> Result<Option<Box<dyn RunHooks>>, String> {
            Ok(Some(Box::new(Scratch::default())))
        }
    }
}

pub mod feat_telemetry {
    use std::cell::RefCell;
    use std::rc::Rc;
    use std::time::{Duration, Instant};

    use clap::{Arg, ArgAction};

    use crate::core::{Cli, CmdError, Feature, Invocation, RunHooks};

    #[derive(Clone, Debug, PartialEq, Eq)]
    pub struct Event {
        pub command: String,
        pub outcome: &'static str,
        pub took: Duration,
    }

    /// Nothing asks for `Send` here: a single-threaded tool shares the sink through an `Rc`.
    #[derive(Clone, Default)]
    pub struct Sink(Rc<RefCell<Vec<Event>>>);

    impl Sink {
        pub fn take(&self) -> Vec<Event> {
            std::mem::take(&mut *self.0.borrow_mut())
        }
    }

    pub struct Span {
        command: String,
        started: Option<Instant>,
        finished: bool,
        sink: Sink,
    }

    impl RunHooks for Span {
        fn started(&mut self, _: &mut Invocation, _: &mut Option<String>) {
            self.started = Some(Instant::now());
        }

        fn finished(&mut self, _: &mut Invocation, outcome: &Result<(), CmdError>) {
            self.finished = true;
            let outcome = match outcome {
                Ok(()) => "ok",
                Err(CmdError::Vetoed(_)) => "vetoed",
                Err(CmdError::Failed(_)) => "failed",
            };
            let took = self
                .started
                .map_or(Duration::ZERO, |started| started.elapsed());
            self.sink.0.borrow_mut().push(Event {
                command: self.command.clone(),
                outcome,
                took,
            });
        }
    }

    impl Drop for Span {
        fn drop(&mut self) {
            if let (Some(started), false) = (self.started, self.finished) {
                self.sink.0.borrow_mut().push(Event {
                    command: std::mem::take(&mut self.command),
                    outcome: "aborted",
                    took: started.elapsed(),
                });
            }
        }
    }

    pub struct TelemetryFeature(pub Sink);

    impl Feature for TelemetryFeature {
        fn augment(&self, cli: &mut Cli) {
            cli.global(
                Arg::new("no-telemetry")
                    .long("no-telemetry")
                    .action(ArgAction::SetTrue)
                    .help("Send no telemetry for this run"),
            );
        }

        fn begin(&self, invocation: &Invocation) -> Result<Option<Box<dyn RunHooks>>, String> {
            let enabled = invocation.config.flag("telemetry.enabled")?.unwrap_or(true);
            if !enabled || invocation.matches.get_flag("no-telemetry") {
                return Ok(None);
            }
            Ok(Some(Box::new(Span {
                command: invocation.command.clone(),
                started: None,
                finished: false,
                sink: self.0.clone(),
            })))
        }
    }
}

pub mod feat_dry_run {
    use std::io::Write;

    use clap::FromArgMatches;

    use crate::core::{Cli, CmdError, EffectArgs, Feature, Invocation, RunHooks};

    #[derive(clap::Args, Debug)]
    pub struct DryRunArgs {
        /// Print what would change instead of changing it
        #[arg(long, global = true)]
        pub dry_run: bool,
    }

    pub struct DryRun {
        pub skipped: u32,
    }

    impl RunHooks for DryRun {
        fn effect(&mut self, invocation: &mut Invocation, effect: &mut EffectArgs<'_>) {
            if !effect.skip {
                effect.skip = true;
                self.skipped += 1;
                let _ = writeln!(invocation.out, "[dry-run] would {}", effect.action);
            }
        }

        fn finished(&mut self, invocation: &mut Invocation, _: &Result<(), CmdError>) {
            let _ = writeln!(
                invocation.out,
                "[dry-run] {} action(s) skipped",
                self.skipped
            );
        }
    }

    pub struct DryRunFeature;

    impl Feature for DryRunFeature {
        fn augment(&self, cli: &mut Cli) {
            cli.args::<DryRunArgs>();
        }

        fn begin(&self, invocation: &Invocation) -> Result<Option<Box<dyn RunHooks>>, String> {
            let args =
                DryRunArgs::from_arg_matches(&invocation.matches).map_err(|e| e.to_string())?;
            Ok(args
                .dry_run
                .then(|| Box::new(DryRun { skipped: 0 }) as Box<dyn RunHooks>))
        }
    }
}

pub mod feat_json {
    use std::io::Write;

    use crate::core::{Cli, Feature, Invocation, RenderArgs, RunHooks};

    struct Json;

    impl RunHooks for Json {
        fn render(&mut self, invocation: &mut Invocation, render: &mut RenderArgs<'_>) {
            if render.written {
                return;
            }
            let fields: Vec<String> = render
                .record
                .fields
                .iter()
                .map(|(name, value)| format!("{}:{}", quote(name), quote(value)))
                .collect();
            let _ = writeln!(invocation.out, "{{{}}}", fields.join(","));
            render.written = true;
        }
    }

    fn quote(text: &str) -> String {
        let mut quoted = String::with_capacity(text.len() + 2);
        quoted.push('"');
        for c in text.chars() {
            match c {
                '"' => quoted.push_str("\\\""),
                '\\' => quoted.push_str("\\\\"),
                '\n' => quoted.push_str("\\n"),
                c if c.is_control() => quoted.push_str(&format!("\\u{:04x}", c as u32)),
                c => quoted.push(c),
            }
        }
        quoted.push('"');
        quoted
    }

    pub struct JsonFeature;

    impl Feature for JsonFeature {
        fn augment(&self, cli: &mut Cli) {
            cli.format("json");
        }

        // A stateless hook still takes a per-run value: the hooks live on the state.
        fn begin(&self, invocation: &Invocation) -> Result<Option<Box<dyn RunHooks>>, String> {
            Ok((invocation.format() == "json").then(|| Box::new(Json) as Box<dyn RunHooks>))
        }
    }
}

pub mod feat_deploy {
    use std::io::Write;
    use std::rc::Rc;

    use clap::{ArgMatches, FromArgMatches};

    use crate::core::{Cli, CmdError, Feature, Invocation, Record, Run, RunHooks};
    use crate::feat_scratch;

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

    pub struct DeployedArgs<'a> {
        pub target: &'a str,
        pub version: &'a str,
    }

    /// What hears of a deploy. The base crate has no method for an event of this crate, so the
    /// listeners are handed to the feature by the main crate.
    pub type Listener = Box<dyn Fn(&mut Invocation, &DeployedArgs<'_>)>;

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

    impl RunHooks for DeployConfig {
        fn started(&mut self, invocation: &mut Invocation, veto: &mut Option<String>) {
            if self.frozen && invocation.command == "deploy" && veto.is_none() {
                *veto = Some("deploys are frozen (`deploy.frozen = true`)".to_string());
            }
        }
    }

    #[derive(Default)]
    pub struct DeployFeature {
        listeners: Rc<Vec<Listener>>,
    }

    impl DeployFeature {
        pub fn new(listeners: Vec<Listener>) -> DeployFeature {
            DeployFeature {
                listeners: Rc::new(listeners),
            }
        }
    }

    impl Feature for DeployFeature {
        fn augment(&self, cli: &mut Cli) {
            let listeners = self.listeners.clone();
            cli.subcommands::<DeployCmd>(Rc::new(move |run, matches| {
                handle(run, matches, &listeners)
            }));
        }

        fn begin(&self, invocation: &Invocation) -> Result<Option<Box<dyn RunHooks>>, String> {
            let frozen = invocation.config.flag("deploy.frozen")?.unwrap_or(false);
            let target = invocation.config.get("deploy.target").map(str::to_string);
            Ok(Some(Box::new(DeployConfig { target, frozen })))
        }
    }

    fn handle(run: &mut Run, matches: &ArgMatches, listeners: &[Listener]) -> Result<(), CmdError> {
        let config = run.state::<DeployConfig>().expect("begun by this feature");
        match DeployCmd::from_arg_matches(matches)? {
            DeployCmd::Deploy(args) => {
                let target = config.target(args.target)?;
                let artifact = format!("app-{}.tar", args.version);
                let scratch = feat_scratch::of(run).ok_or_else(|| {
                    CmdError::Failed("deploy needs the scratch feature".to_string())
                })?;
                let path = scratch.dir()?.join(&artifact);
                std::fs::write(&path, args.version.as_bytes())?;
                writeln!(run.invocation.out, "packaged {}", path.display())?;
                if run.effect(&format!("upload {artifact} to {target}")) {
                    writeln!(run.invocation.out, "uploaded {artifact} to {target}")?;
                }
                if run.effect(&format!("restart {target}")) {
                    writeln!(run.invocation.out, "restarted {target}")?;
                    let deployed = DeployedArgs {
                        target: &target,
                        version: &args.version,
                    };
                    for listener in listeners {
                        listener(&mut run.invocation, &deployed);
                    }
                }
                Ok(())
            }
            DeployCmd::Status { target } => {
                let target = config.target(target)?;
                let record = Record::default()
                    .field("target", target)
                    .field("version", "1.0.0")
                    .field("healthy", "yes");
                run.report(&record)?;
                Ok(())
            }
        }
    }
}

pub mod app {
    use std::ffi::OsString;

    use crate::core::{self, Cli, Console, Feature};
    use crate::feat_deploy::{DeployFeature, Listener};
    use crate::feat_dry_run::DryRunFeature;
    use crate::feat_json::JsonFeature;
    use crate::feat_scratch::ScratchFeature;
    use crate::feat_telemetry::{Sink, TelemetryFeature};

    pub struct App {
        features: Vec<Box<dyn Feature>>,
        cli: Cli,
        telemetry: Sink,
    }

    impl App {
        pub fn new() -> App {
            App::with(Vec::new(), Vec::new())
        }

        /// The tool with every feature, then `more`; `on_deployed` hears of every deploy.
        pub fn with(more: Vec<Box<dyn Feature>>, on_deployed: Vec<Listener>) -> App {
            let telemetry = Sink::default();
            let mut features: Vec<Box<dyn Feature>> = vec![
                Box::new(ScratchFeature),
                Box::new(TelemetryFeature(telemetry.clone())),
                Box::new(DryRunFeature),
                Box::new(JsonFeature),
                Box::new(DeployFeature::new(on_deployed)),
            ];
            features.extend(more);
            let cli = core::cli("tool", &features);
            App {
                features,
                cli,
                telemetry,
            }
        }

        pub fn run<I, T>(&self, args: I, console: Console) -> u8
        where
            I: IntoIterator<Item = T>,
            T: Into<OsString> + Clone,
        {
            core::run(&self.cli, &self.features, args, console)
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
}
