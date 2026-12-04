//! The scenarios of `tool`'s tests, run against the version without `di`. Where the two
//! versions behave differently, the test says so.

use std::cell::RefCell;
use std::io::{self, Write};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::rc::Rc;

use clap::Command;
use plain_tool::app::App;
use plain_tool::core::{Cli, CmdError, Console, Feature, Run};
use plain_tool::feat_scratch;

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

fn telemetry(app: &App) -> Vec<String> {
    app.telemetry()
        .take()
        .into_iter()
        .map(|event| format!("{} {}", event.command, event.outcome))
        .collect()
}

fn config_file(name: &str, text: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("plain-test-{}-{name}.conf", std::process::id()));
    std::fs::write(&path, text).expect("the temp dir is writable");
    path
}

#[test]
fn help_lists_what_the_features_contribute() {
    let help = run(&App::new(), &["--help"]);
    assert_eq!(help.code, 0);
    for expected in [
        "deploy  Package",
        "status  Show",
        "--dry-run",
        "--no-telemetry",
        "text, json",
    ] {
        assert!(
            help.out.contains(expected),
            "`{expected}` is missing from:\n{}",
            help.out
        );
    }
}

#[test]
fn deploy_dry_run_and_formats_behave_as_in_the_di_version() {
    let app = App::new();
    let deploy = run(&app, &["deploy", "prod", "--version", "2.1.0"]);
    let lines: Vec<&str> = deploy.out.lines().skip(1).collect();
    assert_eq!(lines, ["uploaded app-2.1.0.tar to prod", "restarted prod"]);
    let dir = deploy
        .out
        .lines()
        .next()
        .unwrap()
        .strip_prefix("packaged ")
        .unwrap();
    assert!(!PathBuf::from(dir).parent().unwrap().exists());

    let dry = run(&app, &["deploy", "prod", "--dry-run"]);
    let lines: Vec<&str> = dry.out.lines().skip(1).collect();
    assert_eq!(
        lines,
        [
            "[dry-run] would upload app-1.0.0.tar to prod",
            "[dry-run] would restart prod",
            "[dry-run] 2 action(s) skipped",
        ]
    );

    let json = run(&app, &["status", "prod", "--format", "json"]);
    assert_eq!(
        json.out,
        "{\"target\":\"prod\",\"version\":\"1.0.0\",\"healthy\":\"yes\"}\n"
    );
    assert_eq!(telemetry(&app), ["deploy ok", "deploy ok", "status ok"]);
}

#[test]
fn configuration_problems_and_the_freeze() {
    let app = App::new();
    let bad = config_file(
        "bad",
        "deploy.frozen = maybe\ntelemetry.enabled = sometimes\n",
    );
    let deploy = run(&app, &["--config", bad.to_str().unwrap(), "deploy", "prod"]);
    assert_eq!(deploy.code, 2);
    assert_eq!(
        deploy.err,
        "error: telemetry.enabled: expected `true` or `false`, found `sometimes`\n\
         error: deploy.frozen: expected `true` or `false`, found `maybe`\n"
    );

    let frozen = config_file("frozen", "deploy.target = prod\ndeploy.frozen = true\n");
    let deploy = run(&app, &["deploy", "--config", frozen.to_str().unwrap()]);
    assert_eq!(deploy.code, 1);
    assert_eq!(
        deploy.err,
        "error: vetoed: deploys are frozen (`deploy.frozen = true`)\n"
    );
    assert_eq!(telemetry(&app), ["deploy vetoed"]);
    let _ = std::fs::remove_file(bad);
    let _ = std::fs::remove_file(frozen);
}

#[test]
fn a_listener_hears_of_deploys_through_the_main_crate() {
    let notices = Rc::new(RefCell::new(Vec::new()));
    let sink = notices.clone();
    let app = App::with(
        Vec::new(),
        vec![Box::new(move |_, deployed| {
            sink.borrow_mut().push(format!(
                "{} is now on {}",
                deployed.version, deployed.target
            ));
        })],
    );
    run(&app, &["deploy", "prod", "--version", "3.0.0"]);
    run(&app, &["deploy", "prod", "--dry-run"]);
    assert_eq!(*notices.borrow(), ["3.0.0 is now on prod"]);
}

#[test]
fn a_panicking_command_still_cleans_up() {
    struct Crash;
    impl Feature for Crash {
        fn augment(&self, cli: &mut Cli) {
            cli.subcommand(
                Command::new("crash").hide(true),
                Rc::new(
                    |run: &mut Run, _: &clap::ArgMatches| -> Result<(), CmdError> {
                        let dir = feat_scratch::of(run).expect("begun").dir()?.to_path_buf();
                        writeln!(run.invocation.out, "{}", dir.display())?;
                        panic!("the crash command crashes");
                    },
                ),
            );
        }
    }
    let app = App::with(vec![Box::new(Crash)], Vec::new());
    let out = Buffer::default();
    let console = Console {
        out: Box::new(out.clone()),
        err: Box::new(io::sink()),
    };
    let panicked = catch_unwind(AssertUnwindSafe(|| app.run(["tool", "crash"], console)));
    assert!(panicked.is_err());
    assert!(!PathBuf::from(out.text().trim()).exists());
    assert_eq!(telemetry(&app), ["crash aborted"]);
}
