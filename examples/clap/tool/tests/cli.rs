//! Runs of the tool in this process: arguments from a list, output into buffers.
//!
//! Some tests play a feature crate of their own through `App::with`: it registers after every
//! feature of the tool, as a crate the main crate adds last would.

use std::cell::RefCell;
use std::io::{self, Write};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use clap::{Arg, ArgAction, Command};
use di::Scope;
use feat_deploy::{DeployPlugin, Deployed};
use feat_json::JsonPlugin;
use feat_scratch::ScratchPlugin;
use tool::App;
use tool_core::{Cli, Console, Invocation};

/// A buffer that the test keeps a handle to while the invocation owns the other.
#[derive(Clone, Default)]
struct Buffer(Rc<RefCell<Vec<u8>>>);

impl Write for Buffer {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.borrow_mut().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl Buffer {
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.0.borrow()).into_owned()
    }
}

struct Output {
    code: u8,
    out: String,
    err: String,
}

fn run(app: &App, args: &[&str]) -> Output {
    let (out, err) = (Buffer::default(), Buffer::default());
    let console = Console {
        out: Box::new(out.clone()),
        err: Box::new(err.clone()),
    };
    let code = app.run(std::iter::once("tool").chain(args.iter().copied()), console);
    Output {
        code,
        out: out.text(),
        err: err.text(),
    }
}

/// The telemetry events so far, as `command outcome`.
fn telemetry(app: &App) -> Vec<String> {
    app.telemetry()
        .take()
        .into_iter()
        .map(|event| format!("{} {}", event.command, event.outcome))
        .collect()
}

/// A configuration file with `text`, removed when the value is dropped.
struct ConfigFile(PathBuf);

impl ConfigFile {
    fn new(name: &str, text: &str) -> ConfigFile {
        let path =
            std::env::temp_dir().join(format!("tool-test-{}-{name}.conf", std::process::id()));
        std::fs::write(&path, text).expect("the temp dir is writable");
        ConfigFile(path)
    }

    fn arg(&self) -> &str {
        self.0.to_str().expect("a UTF-8 temp path")
    }
}

impl Drop for ConfigFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// The scratch directory a deploy printed it packaged into.
fn packaged_dir(out: &str) -> PathBuf {
    let line = out
        .lines()
        .find_map(|line| line.strip_prefix("packaged "))
        .expect("a packaged line");
    PathBuf::from(line)
        .parent()
        .expect("a file in the scratch dir")
        .to_path_buf()
}

#[test]
fn help_lists_what_the_features_contribute() {
    let app = App::new();
    let help = run(&app, &["--help"]);
    assert_eq!(help.code, 0);
    assert_eq!(help.err, "");
    for expected in [
        "deploy  Package the app and roll it out to a target",
        "status  Show what runs on a target",
        "--dry-run",
        "--no-telemetry",
        "[possible values: text, json]",
    ] {
        assert!(
            help.out.contains(expected),
            "`{expected}` is missing from:\n{}",
            help.out
        );
    }
    // Clap answers `--help` before an invocation exists: no run, no telemetry.
    assert!(telemetry(&app).is_empty());
}

#[test]
fn deploy_runs_its_effects_and_cleans_up_after_itself() {
    let app = App::new();
    let deploy = run(&app, &["deploy", "prod", "--version", "2.1.0"]);
    assert_eq!(deploy.code, 0, "{}", deploy.err);
    let lines: Vec<&str> = deploy.out.lines().skip(1).collect();
    assert_eq!(lines, ["uploaded app-2.1.0.tar to prod", "restarted prod"]);
    // The scratch directory existed during the run and was removed with the invocation.
    assert!(!packaged_dir(&deploy.out).exists());
    assert_eq!(telemetry(&app), ["deploy ok"]);
}

#[test]
fn dry_run_skips_every_effect_wherever_the_flag_is() {
    let app = App::new();
    for args in [
        &["--dry-run", "deploy", "prod"],
        &["deploy", "prod", "--dry-run"],
    ] {
        let dry = run(&app, args);
        assert_eq!(dry.code, 0, "{}", dry.err);
        let lines: Vec<&str> = dry.out.lines().skip(1).collect();
        assert_eq!(
            lines,
            [
                "[dry-run] would upload app-1.0.0.tar to prod",
                "[dry-run] would restart prod",
                "[dry-run] 2 action(s) skipped",
            ]
        );
    }
}

#[test]
fn records_are_printed_in_the_chosen_format() {
    let app = App::new();
    let text = run(&app, &["status", "prod"]);
    assert_eq!(text.out, "target: prod\nversion: 1.0.0\nhealthy: yes\n");
    let json = run(&app, &["status", "prod", "--format", "json"]);
    assert_eq!(
        json.out,
        "{\"target\":\"prod\",\"version\":\"1.0.0\",\"healthy\":\"yes\"}\n"
    );
    let unknown = run(&app, &["status", "prod", "--format", "yaml"]);
    assert_eq!(unknown.code, 2);
    assert!(
        unknown.err.contains("[possible values: text, json]"),
        "{}",
        unknown.err
    );
}

#[test]
fn configuration_gives_the_target_and_can_freeze_deploys() {
    let app = App::new();
    let config = ConfigFile::new("target", "deploy.target = staging\n");
    let status = run(&app, &["--config", config.arg(), "status"]);
    assert_eq!(status.out.lines().next(), Some("target: staging"));

    let frozen = ConfigFile::new("frozen", "deploy.target = prod\ndeploy.frozen = true\n");
    let deploy = run(&app, &["deploy", "--config", frozen.arg()]);
    assert_eq!(deploy.code, 1);
    assert_eq!(deploy.out, "");
    assert_eq!(
        deploy.err,
        "error: vetoed: deploys are frozen (`deploy.frozen = true`)\n"
    );
    // Telemetry's `Started` hook ran before the veto, and `Finished` came with the veto.
    assert_eq!(telemetry(&app), ["status ok", "deploy vetoed"]);
}

#[test]
fn a_problem_in_the_configuration_is_reported_and_nothing_starts() {
    let app = App::new();
    let config = ConfigFile::new(
        "bad",
        "deploy.frozen = maybe\ntelemetry.enabled = sometimes\n",
    );
    let deploy = run(&app, &["--config", config.arg(), "deploy", "prod"]);
    assert_eq!(deploy.code, 2);
    assert_eq!(deploy.out, "");
    // The first constructor that fails ends the create: telemetry's runs before deploy's, so
    // deploy's key is not looked at.
    assert_eq!(
        deploy.err,
        "error: telemetry.enabled: expected `true` or `false`, found `sometimes`\n"
    );
    assert!(telemetry(&app).is_empty());

    let config = ConfigFile::new("bad-deploy", "deploy.frozen = maybe\n");
    let deploy = run(&app, &["--config", config.arg(), "deploy", "prod"]);
    assert_eq!(deploy.code, 2);
    assert_eq!(
        deploy.err,
        "error: deploy.frozen: expected `true` or `false`, found `maybe`\n"
    );
    // Telemetry's span was built and dropped with the failed create, before `Started`.
    assert!(telemetry(&app).is_empty());

    let missing = run(&app, &["--config", "no-such-file.conf", "status", "prod"]);
    assert_eq!(missing.code, 2);
    assert!(
        missing
            .err
            .starts_with("error: cannot read no-such-file.conf"),
        "{}",
        missing.err
    );
}

#[test]
fn no_telemetry_turns_the_span_off_for_one_run() {
    let app = App::new();
    run(&app, &["--no-telemetry", "status", "prod"]);
    run(&app, &["status", "prod"]);
    assert_eq!(telemetry(&app), ["status ok"]);
}

#[test]
fn a_failed_command_is_reported_and_exits_with_1() {
    let app = App::new();
    let deploy = run(&app, &["deploy"]);
    assert_eq!(deploy.code, 1);
    assert_eq!(
        deploy.err,
        "error: no target given and no `deploy.target` configured\n"
    );
    assert_eq!(telemetry(&app), ["deploy failed"]);
}

#[test]
fn clap_errors_come_before_any_invocation() {
    let app = App::new();
    let unknown = run(&app, &["bogus"]);
    assert_eq!(unknown.code, 2);
    assert!(
        unknown
            .err
            .starts_with("error: unrecognized subcommand 'bogus'"),
        "{}",
        unknown.err
    );
    let bare = run(&app, &[]);
    assert_eq!(bare.code, 2);
    assert!(
        bare.err.contains("Usage: tool [OPTIONS] <COMMAND>"),
        "{}",
        bare.err
    );
}

/// A feature crate that hooks an event of `feat-deploy`, which the base crate does not know.
#[test]
fn a_feature_hooks_an_event_that_another_feature_defines() {
    let notices = Arc::new(Mutex::new(Vec::new()));
    let sink = notices.clone();
    let app = App::with(move |builder| {
        builder.on_mut::<Deployed>(move |_, _: &mut Invocation, deployed| {
            let notice = format!("{} is now on {}", deployed.version, deployed.target);
            sink.lock().unwrap().push(notice);
        });
    });
    run(&app, &["deploy", "prod", "--version", "3.0.0"]);
    run(&app, &["deploy", "prod", "--dry-run"]);
    assert_eq!(*notices.lock().unwrap(), ["3.0.0 is now on prod"]);
}

/// A feature crate whose command panics: the per-run state of every feature is dropped while
/// the panic unwinds, and the telemetry span reports the run as aborted.
#[test]
fn a_panicking_command_still_cleans_up() {
    fn crash(
        invocation: &mut Scope<Invocation>,
        _: di::Cx<'_>,
        _: &clap::ArgMatches,
    ) -> Result<(), tool_core::CmdError> {
        let scratch = feat_scratch::of(invocation).expect("registered");
        let dir = scratch.dir()?.to_path_buf();
        writeln!(invocation.out, "{}", dir.display())?;
        panic!("the crash command crashes");
    }
    let app = App::with(|builder| {
        builder.attach(|_, cli: &mut Cli| cli.subcommand(Command::new("crash").hide(true), crash));
    });

    let out = Buffer::default();
    let console = Console {
        out: Box::new(out.clone()),
        err: Box::new(io::sink()),
    };
    let panicked = catch_unwind(AssertUnwindSafe(|| app.run(["tool", "crash"], console)));
    assert!(panicked.is_err());

    let dir = PathBuf::from(out.text().trim());
    assert!(dir.starts_with(std::env::temp_dir()), "{dir:?}");
    assert!(!dir.exists(), "the scratch dir was removed while unwinding");
    assert_eq!(telemetry(&app), ["crash aborted"]);
    // The registry and the command tree are still usable after the panic.
    assert_eq!(run(&app, &["status", "prod"]).code, 0);
}

/// Runs `args` with a registry that `register` fills; returns the exit code, the output and the
/// errors.
fn run_with(register: impl FnOnce(&mut di::Builder), args: &[&str]) -> Output {
    let mut builder = di::Builder::new();
    register(&mut builder);
    let registry = builder.build();
    let cli = tool_core::cli(registry.cx(), "tool");
    let (out, err) = (Buffer::default(), Buffer::default());
    let console = Console {
        out: Box::new(out.clone()),
        err: Box::new(err.clone()),
    };
    let args = std::iter::once("tool").chain(args.iter().copied());
    let code = tool_core::run(registry.cx(), &cli, args, console);
    Output {
        code,
        out: out.text(),
        err: err.text(),
    }
}

/// A main crate that forgets `feat-scratch`, which `feat-deploy` needs: `feat-deploy` adds it
/// itself. A main crate that disables it gets a deploy that fails when it looks for it.
#[test]
fn a_feature_brings_the_feature_it_needs_unless_the_app_disables_it() {
    let forgotten = run_with(|builder| builder.add(DeployPlugin), &["deploy", "prod"]);
    assert_eq!(forgotten.code, 0, "{}", forgotten.err);
    assert!(forgotten.out.starts_with("packaged "), "{}", forgotten.out);

    let disabled = run_with(
        |builder| {
            builder.disable::<ScratchPlugin>();
            builder.add(DeployPlugin);
        },
        &["deploy", "prod"],
    );
    assert_eq!(disabled.code, 1);
    assert_eq!(disabled.err, "error: deploy needs the scratch feature\n");
}

/// A feature without configuration, added twice: its plugin type is zero-sized, so the second
/// `add` does nothing. `json` is offered once and a record is written once.
#[test]
fn a_feature_without_configuration_added_twice_runs_once() {
    let mut builder = di::Builder::new();
    builder.add(JsonPlugin);
    builder.add(JsonPlugin);
    builder.add(DeployPlugin);
    let registry = builder.build();
    let cli = tool_core::cli(registry.cx(), "tool");
    let format = cli
        .command()
        .get_arguments()
        .find(|arg| arg.get_id() == "format")
        .unwrap();
    let values: Vec<String> = format
        .get_possible_values()
        .iter()
        .map(|value| value.get_name().to_string())
        .collect();
    assert_eq!(values, ["text", "json"]);

    let out = Buffer::default();
    let console = Console {
        out: Box::new(out.clone()),
        err: Box::new(io::sink()),
    };
    tool_core::run(
        registry.cx(),
        &cli,
        ["tool", "status", "prod", "--format", "json"],
        console,
    );
    assert_eq!(out.text().lines().count(), 1);
}

/// Two feature crates that both add `--dry-run`. `di` accepts both patches; clap's debug
/// assertions find the clash at the first parse, and a release build does not check.
#[test]
#[cfg(debug_assertions)]
#[should_panic(expected = "Long option names must be unique for each argument")]
fn two_features_with_the_same_flag_clash_at_the_first_parse() {
    let app = App::with(|builder| {
        builder.attach(|_, cli: &mut Cli| {
            cli.global(
                Arg::new("simulate")
                    .long("dry-run")
                    .action(ArgAction::SetTrue),
            );
        });
    });
    run(&app, &["status", "prod"]);
}
