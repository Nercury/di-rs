//! What the checks share: their result type, panics caught with message and place, the cargo of
//! the toolchain in use, child processes of this program, and the sources of the workspace.

use std::fmt::Display;
use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;

/// What a check found: evidence lines when it passed, the reason when it failed.
pub type Outcome = Result<Vec<String>, String>;

pub fn ensure(condition: bool, why: impl Display) -> Result<(), String> {
    if condition { Ok(()) } else { Err(why.to_string()) }
}

/// A panic that [`caught`] stopped.
#[derive(Debug)]
pub struct Caught {
    pub message: String,
    /// `file:line:column` of where the panic was raised.
    pub raised_at: String,
}

/// Where the panic that is being caught was raised. Written by the hook [`caught`] installs.
static RAISED_AT: Mutex<String> = Mutex::new(String::new());

/// Runs `f` with the panic output silenced and returns the panic it ended in, if it did.
pub fn caught<R>(f: impl FnOnce() -> R) -> Result<R, Caught> {
    let hook = panic::take_hook();
    panic::set_hook(Box::new(|info| {
        let at = info.location().map(|location| location.to_string()).unwrap_or_default();
        *RAISED_AT.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = at;
    }));
    let result = panic::catch_unwind(AssertUnwindSafe(f));
    panic::set_hook(hook);
    result.map_err(|payload| {
        let message = match payload.downcast::<String>() {
            Ok(message) => *message,
            Err(payload) => payload.downcast::<&str>().map(|message| message.to_string()).unwrap_or_default(),
        };
        let raised_at = RAISED_AT.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone();
        Caught { message, raised_at }
    })
}

/// The root of this workspace.
pub fn workspace() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

/// `debug` or `release`: the profile this program was built with.
pub fn profile() -> &'static str {
    if cfg!(debug_assertions) { "debug" } else { "release" }
}

/// The cargo that built this program when it runs under `cargo run`, the stable one otherwise.
/// Its working directory is the workspace root.
pub fn cargo() -> Command {
    let mut command = match std::env::var_os("CARGO") {
        Some(cargo) => Command::new(cargo),
        None => {
            let mut command = Command::new("cargo");
            command.arg("+stable");
            command
        }
    };
    command.current_dir(workspace());
    command
}

/// What a finished process left behind.
pub struct Finished {
    pub success: bool,
    /// The exit status as the platform words it.
    pub status: String,
    pub stdout: String,
    pub stderr: String,
}

pub fn run(command: &mut Command) -> Result<Finished, String> {
    let output = command.output().map_err(|error| format!("{:?} did not start: {error}", command.get_program()))?;
    Ok(Finished {
        success: output.status.success(),
        status: output.status.to_string(),
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
    })
}

/// Runs this program again as `app --probe <args>`: for what may end the process it runs in.
pub fn probe(args: &[&str]) -> Result<Finished, String> {
    let program = std::env::current_exe().map_err(|error| format!("the path of this program: {error}"))?;
    run(Command::new(program).arg("--probe").args(args))
}

/// Every `.rs` file below `<workspace>/<package>/src`, with its path relative to the workspace.
pub fn sources(package: &str) -> Result<Vec<(String, String)>, String> {
    fn collect(dir: &Path, shown: &str, files: &mut Vec<(String, String)>) -> Result<(), String> {
        let entries = std::fs::read_dir(dir).map_err(|error| format!("{shown}: {error}"))?;
        for entry in entries {
            let path = entry.map_err(|error| error.to_string())?.path();
            let name = path.file_name().and_then(|name| name.to_str()).unwrap_or_default().to_string();
            let shown = format!("{shown}/{name}");
            if path.is_dir() {
                collect(&path, &shown, files)?;
            } else if name.ends_with(".rs") {
                let text = std::fs::read_to_string(&path).map_err(|error| format!("{shown}: {error}"))?;
                files.push((shown, text));
            }
        }
        Ok(())
    }
    let mut files = Vec::new();
    let shown = format!("{package}/src");
    collect(&workspace().join(package).join("src"), &shown, &mut files)?;
    files.sort();
    Ok(files)
}

/// The identifiers and keywords of `text`, in order.
pub fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !(c.is_alphanumeric() || c == '_')).filter(|word| !word.is_empty())
}
