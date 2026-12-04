//! Moves a measurement into a process that can be trusted with it, as far as that is possible.
//!
//! Five things were found to distort timings on the machine this build was made on (Windows 11,
//! MSVC, four fast and eight compact cores with two logical processors each):
//!
//! - **Where the thread runs.** A compact core takes 1.5 times as long (1.21 ns against 0.80 ns
//!   for one step of the calibration's multiplication chain), and a process that is started
//!   without more ado was moved to the compact cores after about three seconds of work.
//!   [`settle`] deals with it: it runs the program a second time, through `cmd /c start`, at high
//!   priority and pinned to one processor that a short calibration shows to be among the fastest,
//!   and exits with that run's status. Pinned to all eight fast processors instead of one, a full
//!   run threw away 267 of its timed runs because the calibration around them was slow; pinned to
//!   one, 48 to 64.
//! - **The state of the system heap.** Windows serves a block size from its low-fragmentation
//!   front end once enough blocks of that size are alive, and from a slower path before: with
//!   no block kept alive one allocation plus one free took 35 ns, with 17 blocks of every size
//!   kept alive 21 ns. With the front end in use the cost still switched between those two
//!   values, for thousands of pairs in a row, and which one it was depended on how many blocks
//!   of the size were alive: with 32 or with 40 blocks kept it was 35 ns in every sample, with 48
//!   or 64 it was 21 ns. Other allocations in between flipped it. The holes that
//!   [`crate::timing::Bench`] leaves between the blocks it keeps took the persistently slow
//!   states away; 5 to 10% of the samples stayed slow. The calibration around every run in
//!   [`crate::timing`] finds some of those and the run is taken again. Not all: the heap can be
//!   slow for one workload while the calibration is served at full speed. The scenario's create
//!   and drop took 160 ns in one process and 133 to 137 ns in the next three of the same
//!   executable, and one 24-byte block 32 ns instead of 21 ns in two of three processes. The
//!   rows that allocate are therefore taken in several states of the heap and report the
//!   fastest ([`crate::timing::Bench::in_heap_states`]).
//! - **Cargo as the parent process.** The builds this design came from measured code that
//!   allocates up to three times slower when their harness was started by `cargo run` than when
//!   the same executable was started directly, and traced it to the state of the heap. With the
//!   holes described above this harness measured the same either way when it was written.
//!   [`settle`] still says when it was started through cargo, since the direct start is the one
//!   that was checked most.
//! - **Where the stack lies, and when.** The same workload on the same data differed by up to
//!   3 ns between positions of the stack and by 1 to 5 ns between repeats at one position.
//!   Every row that is compared with another one is therefore taken several times, at as many
//!   positions ([`crate::timing::Bench::in_placements`]).
//! - **The build of the measuring program.** Two forms of one comparison that differed in
//!   nothing but how `main` held a window disagreed by 9 ns about the same code, in every
//!   process of each. The cause was not found, and nothing here removes it
//!   ([`crate::timing`] has what was tried); a comparison has to hold in more than one build.
//!
//! What remains is other work on the machine. It shows as single runs that take 10 to 40% longer
//! than the rest. A measurement reports its fastest run, and `SPREAD` lines say how far the median
//! and the slowest run were from it.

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
            "INFO started through cargo: the builds this design came from measured code that allocates up to three \
             times slower that way (see measure::launch). For the timings start the built executable itself: \
             target\\release\\{}",
            program.file_name().unwrap_or_default().display()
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
    let fast: Vec<usize> = (0..processors).filter(|&processor| steps[processor] <= fastest * FAST).collect();
    // The last of them. Which one is arbitrary, as long as the thread stays on it.
    let Some(&chosen) = fast.last() else { return };
    println!(
        "INFO measuring in a second process, started through `cmd /c start` at high priority and pinned to processor \
         {chosen}, one of the {} fast ones among {processors} (set {SETTLED}=1 to measure in this process)",
        fast.len()
    );
    let mask = format!("{:X}", 1u64 << chosen);
    match start(&["/high", "/affinity", &mask]).args(std::env::args_os().skip(1)).status() {
        Ok(status) => std::process::exit(status.code().unwrap_or(1)),
        Err(error) => println!("INFO cmd did not start ({error}); measuring in this process"),
    }
}
