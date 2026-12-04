//! Measures the editor scenario for the same source linked at different addresses.
//!
//! `cargo +stable run --release -p measure --bin layouts` (optionally `-- <count> <selection>`,
//! for example `-- 6 m4 plain use`; the count defaults to 4, the selection to everything).
//!
//! One executable gives one timing per row, and one process repeats it within a percent or two.
//! That says less than it seems to. While this build was made, two things moved a row by 10 to
//! 17% although the source stayed the same:
//!
//! - **Where the linker put the code.** Sixteen executables were measured in three groups; the
//!   executables of a group were built from the same source and differed in nothing but the
//!   addresses of their functions. In the widest group the scenario's create and drop (m4) took
//!   between 133 and 156 ns, and one resize plus one rendering between 16 and 24 ns more than
//!   the hand-written floor. Most executables of a group were within 3% of each other. Three of
//!   the sixteen stood out in every one of their processes: two were 11 to 14% slower where
//!   children are created, and one took 12 ns more for a rendering that does not allocate. For
//!   one slow and one fast executable the assembly of `di`, of the scenario crates and of the
//!   harness was compared after symbol names, labels and constants were made equal: every
//!   function had the same instructions. The likely mechanism is branch prediction, which keys
//!   on addresses, in rows that are dense with indirect calls; that was not confirmed with
//!   performance counters.
//! - **The process.** One executable measured m4 at 160 ns in one process and at 133 to 137 ns
//!   in the next three. The seven runs of the slow process agreed with each other and the
//!   calibration around them was unremarkable, so nothing marked the result. The rows that
//!   allocate depend on the state of the system heap (see `measure::launch`), and a process can
//!   land in a state that is slow for one of them. Since then `measure` takes those rows in
//!   several states of the heap, reports the fastest and prints the slowest next to it.
//! - **The build of the measuring program.** Builds of one comparison that differed in how
//!   `main` was written or compiled, and not in the code they measured, disagreed about it by
//!   9 ns (`measure::timing`). The draws of this program do not vary that: they move the code
//!   and compile it the same way.
//!
//! One executable in one process therefore shows one draw, and a change to the source that looks
//! like a gain or a loss of a few nanoseconds may be nothing but another draw.
//!
//! This program takes several draws of both kinds. It builds the `measure` binary `count` times,
//! into `target/layout-<n>`, each time with `RUSTFLAGS=--cfg layout_<n>`. No code reads that
//! configuration name. It changes the hash that is part of every symbol name, and with the names
//! the order in which the linker places the functions. Then it runs each executable once and
//! prints for every number of every `RESULT` line the lowest, the median and the highest value:
//!
//! `LAYOUT <result> <field> min=<n> median=<n> max=<n> all=[..]`
//!
//! Counts and sizes are the same in every draw; a `LAYOUT` line whose values differ is a timing.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::path::Path;
use std::process::{Command, ExitCode};

/// The cargo that runs this program under `cargo run`, the stable one otherwise.
fn cargo() -> Command {
    match std::env::var_os("CARGO") {
        Some(cargo) => Command::new(cargo),
        None => {
            let mut command = Command::new("cargo");
            command.arg("+stable");
            command
        }
    }
}

/// The numbers of one `RESULT` line and of the `INFO use: di takes ..` line, as
/// `(result, field, value)`.
fn numbers(line: &str) -> Vec<(String, String, f64)> {
    let mut words = line.split_whitespace();
    match (words.next(), words.next()) {
        (Some("RESULT"), Some(result)) => {
            // `emit hooks=3 ns=..` is a result of its own for every number of hooks.
            let mut result = result.to_string();
            let mut found = Vec::new();
            for word in words {
                let Some((field, value)) = word.split_once('=') else { continue };
                if field == "hooks" {
                    result = format!("{result}-{value}");
                } else if let Ok(value) = value.parse() {
                    found.push((result.clone(), field.to_string(), value));
                }
            }
            found
        }
        (Some("INFO"), Some("use:")) => {
            let value = line.split_whitespace().find_map(|word| word.parse().ok());
            value.map(|value| ("use".to_string(), "di_minus_plain_ns".to_string(), value)).into_iter().collect()
        }
        _ => Vec::new(),
    }
}

fn main() -> ExitCode {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let count = match args.first().and_then(|first| first.parse::<usize>().ok()) {
        Some(count) => {
            args.remove(0);
            count
        }
        None => 4,
    };
    let workspace = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");

    // Per `(result, field)` the value of every layout, in the order of the first output.
    let mut order = Vec::new();
    let mut values: BTreeMap<(String, String), Vec<f64>> = BTreeMap::new();
    for layout in 1..=count {
        let target = format!("target/layout-{layout}");
        eprintln!("layout {layout} of {count}: building into {target} ...");
        let built = cargo()
            .current_dir(&workspace)
            .args(["build", "--release", "--offline", "--quiet", "-p", "measure", "--bin", "measure"])
            .args(["--target-dir", &target])
            .env("RUSTFLAGS", format!("--cfg layout_{layout}"))
            .status();
        if !built.is_ok_and(|status| status.success()) {
            eprintln!("layout {layout}: the build failed");
            return ExitCode::FAILURE;
        }
        let program = workspace.join(&target).join("release").join(format!("measure{}", std::env::consts::EXE_SUFFIX));
        // Without `CARGO` the executable takes itself for started directly.
        let output = match Command::new(&program).args(&args).env_remove("CARGO").output() {
            Ok(output) if output.status.success() => String::from_utf8_lossy(&output.stdout).into_owned(),
            _ => {
                eprintln!("layout {layout}: {} did not finish", program.display());
                return ExitCode::FAILURE;
            }
        };
        for line in output.lines() {
            if line.contains("UNRELIABLE") {
                println!("INFO layout {layout}: {line}");
            }
            for (result, field, value) in numbers(line) {
                let key = (result, field);
                if !values.contains_key(&key) {
                    order.push(key.clone());
                }
                values.entry(key).or_default().push(value);
            }
        }
    }

    for key in order {
        let all = &values[&key];
        let mut sorted = all.clone();
        sorted.sort_by(f64::total_cmp);
        let (min, median, max) = (sorted[0], sorted[sorted.len() / 2], sorted[sorted.len() - 1]);
        let all: Vec<String> = all.iter().map(|value| value.to_string()).collect();
        println!("LAYOUT {} {} min={min} median={median} max={max} all=[{}]", key.0, key.1, all.join(", "));
    }
    ExitCode::SUCCESS
}
