//! Moves a measurement into a process that can be trusted with it, as far as that is possible.
//!
//! Two things were found to distort timings on the machine this build was made on (Windows 11,
//! MSVC, four fast and eight compact cores), often by a factor of two or three:
//!
//! - **Where the thread runs.** A compact core is about 1.5 times slower, and a process started
//!   from a shell without a window is moved to those cores for long stretches. [`settle`] deals
//!   with it: it runs the program a second time, through `cmd /c start`, at high priority and
//!   pinned to the processors that a short calibration shows to be the fastest, and exits with
//!   that run's status.
//! - **A slow process heap under `cargo run`.** In a process that cargo started, and in the
//!   processes that one starts, the system heap turns slow for some block sizes: one allocation
//!   plus one free takes up to 150 ns instead of about 20 ns, while code that does not allocate
//!   keeps its speed. From Git Bash this is usually so from the first allocation; from PowerShell
//!   it set in during the run. The extra time is spent in user mode, without page faults. Such a
//!   process and a normal one show the same environment variables, heap flags, priorities and
//!   loaded modules; a job object alone, a redirected standard stream, a heap warm-up or the
//!   processor in use do not change the outcome, and the cause was not found. The same executable
//!   started directly, from any shell, kept a normal heap in every run. [`settle`] cannot undo
//!   this, so it says so, and the calibration around every run in [`crate::timing`] marks the
//!   results that were taken in that state.

use std::process::{Command, Stdio};

use crate::timing::step_and_pair;

/// Set for the processes [`settle`] starts, so that they do not start others. Set it by hand to
/// measure in the process as it was started.
pub const SETTLED: &str = "MEASURE_SETTLED";

/// The argument that makes the program print the time of one multiplication step and exit.
const CALIBRATE: &str = "--calibrate";

/// How much slower than the fastest processor a processor may be to count as fast.
const FAST: f64 = 1.15;

/// Call first thing in `main`. On Windows, unless [`SETTLED`] is set, this does not return: it
/// runs the program again as the module documentation describes.
pub fn settle() {
    if std::env::args().nth(1).as_deref() == Some(CALIBRATE) {
        println!("{}", step_and_pair().0);
        std::process::exit(0);
    }
    if !cfg!(windows) || std::env::var_os(SETTLED).is_some() {
        return;
    }
    let Ok(program) = std::env::current_exe() else { return };
    if std::env::var_os("CARGO").is_some() {
        println!(
            "INFO started through cargo: on the machine this was written on, timings with allocations taken that way \
             come out up to three times too high (see measure::launch). For timings run {} itself",
            program.display()
        );
    }
    let processors = std::thread::available_parallelism().map_or(1, |count| count.get());
    if processors > 64 {
        // An affinity mask covers one processor group.
        return;
    }
    // `start` takes its first quoted argument as a window title, hence the empty one.
    let start = |options: &[&str]| {
        let mut command = Command::new("cmd.exe");
        command.args(["/c", "start", "", "/b", "/wait"]).args(options).arg(&program);
        command.env(SETTLED, "1").stdin(Stdio::null());
        command
    };

    // The time of a multiplication step on every processor, measured by this program pinned to it.
    let mut steps = Vec::new();
    for processor in 0..processors {
        let mask = format!("{:X}", 1u64 << processor);
        let output = start(&["/affinity", &mask]).arg(CALIBRATE).output();
        let step = output.ok().and_then(|output| String::from_utf8_lossy(&output.stdout).trim().parse::<f64>().ok());
        let Some(step) = step else {
            println!("INFO processor {processor} could not be calibrated; measuring in this process");
            return;
        };
        steps.push(step);
    }
    let fastest = steps.iter().copied().fold(f64::MAX, f64::min);
    let fast: u64 = (0..processors)
        .filter(|&processor| steps[processor] <= fastest * FAST)
        .map(|processor| 1u64 << processor)
        .sum();
    println!(
        "INFO measuring in a second process, started through `cmd /c start` at high priority and pinned to the \
         processors of mask {fast:X}, the fast ones among {processors} (set {SETTLED}=1 to measure in this process)"
    );
    match start(&["/high", "/affinity", &format!("{fast:X}")]).args(std::env::args_os().skip(1)).status() {
        Ok(status) => std::process::exit(status.code().unwrap_or(1)),
        Err(error) => println!("INFO cmd did not start ({error}); measuring in this process"),
    }
}
