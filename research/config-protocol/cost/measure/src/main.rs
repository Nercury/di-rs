//! Check 5: rough build cost of figment, confique and schematic, each doing the same job
//! (read `config/valid/app.toml` and `app.prod.toml`, apply `APP_*` env vars, validate, print
//! four values) in its own probe crate under `cost/`. For each probe and profile it measures,
//! in a fresh target directory under `target/measure/`:
//!
//! - cold `cargo build` (registry sources already downloaded, no artifacts): wall time, CPU
//!   time of cargo and every process it starts (rustc, build scripts, link.exe), and the
//!   number of crates compiled,
//! - rebuild after a one-literal change, made by changing `COST_EDIT_MARKER`, which every
//!   probe reads with `option_env!` (cargo tracks it and recompiles only the probe crate,
//!   re-running its derive macros),
//! - executable size (MSVC keeps debug info in the `.pdb`, so the `.exe` is code and data).
//!
//! Other builds on the same machine inflate both wall and CPU time (shared cores, caches
//! and turbo budget), so before every build the harness waits until no other `rustc` runs
//! and the rest of the machine uses less than six cores (at most a minute before a cold
//! build, 20 seconds before a rebuild). Each cold build is repeated `--runs` times
//! (default 3) in interleaved rounds, so remaining drift hits every probe alike. The
//! report gives the best and median wall and CPU time, and per sample the CPU seconds the
//! rest of the machine used meanwhile ("other load") and the `rustc` processes of other
//! builds seen around it; the summary table uses the best (least disturbed) values.
//! Rebuilds are measured after the last round. Every built executable is run once and
//! must print the expected values (PASS line), so each probe really did the job.
//!
//! Usage, from the workspace root: `cargo +stable run -p measure --release [-- [--runs N]
//! [probe name...]]`; names: baseline, figment, figment+ref, confique, confique+ref,
//! schematic, schematic+ref. The inner cargo calls inherit the toolchain through rustup's
//! `RUSTUP_TOOLCHAIN`, so `+nightly` measures nightly.

#![deny(unsafe_code)]

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

struct Probe {
    name: &'static str,
    package: &'static str,
    features: &'static str,
    what: &'static str,
}

const PROBES: &[Probe] = &[
    Probe {
        name: "baseline",
        package: "cost-baseline",
        features: "",
        what: "serde + toml 1.2; merge, env and validation written by hand",
    },
    Probe {
        name: "figment",
        package: "cost-figment",
        features: "",
        what: "figment 0.10.19 (toml, env) + garde 0.23 (derive) for validation",
    },
    Probe {
        name: "figment+ref",
        package: "cost-figment",
        features: "reference",
        what: "figment probe + schemars 1.2 + serde_json, the kernel's reference input",
    },
    Probe {
        name: "confique",
        package: "cost-confique",
        features: "",
        what: "confique 0.5.0 (toml): layers, env, validation",
    },
    Probe {
        name: "confique+ref",
        package: "cost-confique",
        features: "reference",
        what: "confique probe + confique::toml::template (no extra crates)",
    },
    Probe {
        name: "schematic",
        package: "cost-schematic",
        features: "",
        what: "schematic 0.21.3 (config, env, validate, toml)",
    },
    Probe {
        name: "schematic+ref",
        package: "cost-schematic",
        features: "reference",
        what: "schematic probe + schema, renderer_template",
    },
];

/// What every probe prints for the valid fixture with no `APP_*` variables set.
const EXPECTED: &str = "dsn=smtp://mail.internal:25 timeout_secs=5 title=Engineering blog posts_per_page=20 errors=0";

const REBUILDS: usize = 3;

/// A sample starts once the rest of the machine stays under this many busy cores...
const QUIET_CORES: f64 = 6.0;
/// ...or after this long before a cold build, whichever comes first...
const QUIET_LIMIT_COLD: Duration = Duration::from_secs(60);
/// ...or this long before a rebuild.
const QUIET_LIMIT_REBUILD: Duration = Duration::from_secs(20);

/// Measurement scaffolding, and the only unsafe code in this build: a Windows job object
/// that contains this process, and the machine-wide CPU counters. Every cargo and rustc
/// process started from here inherits the job, so the job's total user + kernel time, read
/// before and after a build, is the CPU cost of that build; the machine's busy time over
/// the same interval, minus that, is the load from everything else.
#[cfg(windows)]
#[allow(unsafe_code)]
mod cpu_time {
    use windows_sys::Win32::Foundation::{CloseHandle, FILETIME, HANDLE};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOBOBJECT_BASIC_ACCOUNTING_INFORMATION,
        JobObjectBasicAccountingInformation, QueryInformationJobObject,
    };
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetSystemTimes};

    /// Busy time of all logical CPUs since boot, in seconds.
    pub fn machine_busy() -> f64 {
        let zero = || FILETIME {
            dwLowDateTime: 0,
            dwHighDateTime: 0,
        };
        let (mut idle, mut kernel, mut user) = (zero(), zero(), zero());
        // SAFETY: each pointer is valid for writing one FILETIME.
        let ok = unsafe { GetSystemTimes(&mut idle, &mut kernel, &mut user) };
        if ok == 0 {
            return f64::NAN;
        }
        let seconds = |t: FILETIME| ((u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime)) as f64 / 1e7;
        // The kernel time includes the idle time.
        seconds(kernel) - seconds(idle) + seconds(user)
    }

    pub struct Accounting {
        job: HANDLE,
    }

    impl Accounting {
        /// Creates an unnamed job and moves this process into it.
        pub fn start() -> Option<Accounting> {
            // SAFETY: null attributes and name are allowed; the handle is checked and is
            // owned by the returned value, which closes it on drop.
            let job = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
            if job.is_null() {
                return None;
            }
            let accounting = Accounting { job };
            // SAFETY: both handles are valid; the pseudo handle of the current process
            // needs no closing.
            let assigned = unsafe { AssignProcessToJobObject(job, GetCurrentProcess()) };
            (assigned != 0).then_some(accounting)
        }

        /// User + kernel time of all processes that have run in the job, in seconds, and
        /// the number of processes the job has seen.
        pub fn read(&self) -> (f64, u32) {
            // SAFETY: the struct is plain data, so all-zero is a valid value.
            let mut info: JOBOBJECT_BASIC_ACCOUNTING_INFORMATION = unsafe { std::mem::zeroed() };
            // SAFETY: the job handle is valid, and the buffer pointer and size describe
            // exactly `info`.
            let ok = unsafe {
                QueryInformationJobObject(
                    self.job,
                    JobObjectBasicAccountingInformation,
                    (&raw mut info).cast(),
                    size_of::<JOBOBJECT_BASIC_ACCOUNTING_INFORMATION>() as u32,
                    std::ptr::null_mut(),
                )
            };
            if ok == 0 {
                return (f64::NAN, 0);
            }
            let cpu = (info.TotalUserTime + info.TotalKernelTime) as f64 / 10_000_000.0;
            (cpu, info.TotalProcesses)
        }
    }

    impl Drop for Accounting {
        fn drop(&mut self) {
            // SAFETY: the handle came from CreateJobObjectW and is closed once.
            unsafe { CloseHandle(self.job) };
        }
    }
}

/// CPU accounting is only implemented with Windows job objects.
#[cfg(not(windows))]
mod cpu_time {
    pub struct Accounting;

    pub fn machine_busy() -> f64 {
        f64::NAN
    }

    impl Accounting {
        pub fn start() -> Option<Accounting> {
            None
        }

        pub fn read(&self) -> (f64, u32) {
            (f64::NAN, 0)
        }
    }
}

/// One timed build.
struct Sample {
    wall: f64,
    cpu: f64,
    /// CPU seconds the rest of the machine used during the build.
    other: f64,
    processes: u32,
    foreign_rustc: Option<usize>,
}

/// Everything measured for one probe in one profile.
struct Measurement<'a> {
    probe: &'a Probe,
    release: bool,
    cold: Vec<Sample>,
    crates_compiled: usize,
    rebuilds: Vec<Sample>,
    executable: PathBuf,
    executable_bytes: u64,
}

impl Measurement<'_> {
    fn profile(&self) -> &'static str {
        if self.release { "release" } else { "debug" }
    }

    fn target_dir(&self, root: &Path) -> PathBuf {
        let name = self.probe.name.replace('+', "-");
        root.join("target").join("measure").join(format!("{name}-{}", self.profile()))
    }
}

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("measure lives in cost/measure inside the workspace")
        .to_path_buf()
}

/// Counts running `rustc` processes. Called only between builds, when this tool runs no
/// compiler, so every process counted belongs to another build on the machine.
fn foreign_rustc() -> Option<usize> {
    let output = if cfg!(windows) {
        Command::new("tasklist")
            .args(["/FI", "IMAGENAME eq rustc.exe", "/NH", "/FO", "CSV"])
            .output()
            .ok()?
    } else {
        Command::new("pgrep").args(["-x", "rustc"]).output().ok()?
    };
    let text = String::from_utf8_lossy(&output.stdout);
    Some(
        text.lines()
            .filter(|line| !cfg!(windows) || line.contains("rustc.exe"))
            .filter(|line| !line.trim().is_empty())
            .count(),
    )
}

/// Waits until no other build's `rustc` runs and the rest of the machine stays under
/// `QUIET_CORES` busy cores for two one-second windows, or until `limit`. Returns the
/// seconds waited.
fn wait_for_quiet(limit: Duration) -> f64 {
    let started = Instant::now();
    let mut quiet_windows = 0;
    while started.elapsed() < limit {
        let before = cpu_time::machine_busy();
        std::thread::sleep(Duration::from_secs(1));
        let cores = cpu_time::machine_busy() - before;
        // Without counters `cores` is NaN, which compares false: the machine counts as quiet.
        let busy = cores >= QUIET_CORES;
        let quiet = foreign_rustc().unwrap_or(0) == 0 && !busy;
        quiet_windows = if quiet { quiet_windows + 1 } else { 0 };
        if quiet_windows == 2 {
            break;
        }
    }
    started.elapsed().as_secs_f64()
}

/// Runs one build and returns its sample and the number of crates cargo compiled.
fn build(root: &Path, accounting: Option<&cpu_time::Accounting>, m: &Measurement, marker: &str) -> (Sample, usize) {
    let mut command = Command::new("cargo");
    command
        .current_dir(root)
        .args(["build", "--locked", "-p", m.probe.package])
        .arg("--target-dir")
        .arg(m.target_dir(root))
        .env("COST_EDIT_MARKER", marker)
        .env_remove("CARGO_TARGET_DIR")
        .env_remove("CARGO_INCREMENTAL")
        .env_remove("RUSTFLAGS")
        .env_remove("CARGO_ENCODED_RUSTFLAGS");
    if m.release {
        command.arg("--release");
    }
    if !m.probe.features.is_empty() {
        command.args(["--features", m.probe.features]);
    }
    let before = foreign_rustc();
    let (cpu_before, processes_before) = accounting.map_or((f64::NAN, 0), |a| a.read());
    let busy_before = cpu_time::machine_busy();
    let started = Instant::now();
    let output = command.output().expect("run cargo");
    let wall = started.elapsed().as_secs_f64();
    let busy = cpu_time::machine_busy() - busy_before;
    let (cpu_after, processes_after) = accounting.map_or((f64::NAN, 0), |a| a.read());
    let after = foreign_rustc();
    let stderr = String::from_utf8_lossy(&output.stderr);
    if !output.status.success() {
        panic!("build of {} failed:\n{stderr}", m.probe.name);
    }
    let crates_compiled = stderr
        .lines()
        .filter(|line| line.trim_start().starts_with("Compiling "))
        .count();
    let foreign_rustc = match (before, after) {
        (Some(a), Some(b)) => Some(a.max(b)),
        _ => None,
    };
    let cpu = cpu_after - cpu_before;
    let sample = Sample {
        wall,
        cpu,
        other: (busy - cpu).max(0.0),
        processes: processes_after - processes_before,
        foreign_rustc,
    };
    (sample, crates_compiled)
}

/// Runs a built probe with every `APP_*` variable removed and returns its stdout.
fn run_probe(executable: &Path) -> String {
    let mut command = Command::new(executable);
    for (name, _) in std::env::vars_os() {
        if name.to_string_lossy().to_ascii_uppercase().starts_with("APP_") {
            command.env_remove(&name);
        }
    }
    match command.output() {
        Ok(output) => String::from_utf8_lossy(&output.stdout).replace("\r\n", "\n"),
        Err(e) => format!("could not run {}: {e}", executable.display()),
    }
}

fn best(values: impl Iterator<Item = f64>) -> f64 {
    values.fold(f64::INFINITY, f64::min)
}

fn median(values: impl Iterator<Item = f64>) -> f64 {
    let mut values: Vec<f64> = values.collect();
    values.sort_by(|a, b| a.total_cmp(b));
    values[values.len() / 2]
}

fn joined(values: impl Iterator<Item = String>) -> String {
    values.collect::<Vec<_>>().join("/")
}

fn mib(bytes: u64) -> f64 {
    bytes as f64 / (1024.0 * 1024.0)
}

fn main() {
    let root = workspace_root();
    let mut runs = 3;
    let mut selected = Vec::new();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--runs" {
            runs = args.next().and_then(|n| n.parse().ok()).filter(|&n| n > 0).expect("--runs takes a positive number");
        } else if PROBES.iter().any(|p| p.name == arg) {
            selected.push(arg);
        } else {
            eprintln!("unknown argument {arg:?}; probes: {}", joined(PROBES.iter().map(|p| p.name.to_string())));
            std::process::exit(2);
        }
    }

    let accounting = cpu_time::Accounting::start();
    let version = |tool: &str| {
        Command::new(tool)
            .arg("--version")
            .current_dir(&root)
            .output()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .unwrap_or_default()
    };
    println!(
        "measuring with {} / {} (RUSTUP_TOOLCHAIN={}), {} logical CPUs, {runs} interleaved cold \
         rounds, {REBUILDS} rebuilds after the last round, CPU accounting {}",
        version("rustc"),
        version("cargo"),
        std::env::var("RUSTUP_TOOLCHAIN").unwrap_or_else(|_| "unset".to_string()),
        std::thread::available_parallelism().map_or(0, |n| n.get()),
        if accounting.is_some() { "on" } else { "unavailable" }
    );

    // Registry downloads are not part of the cost; fetch once before timing anything.
    let fetched = Command::new("cargo")
        .current_dir(&root)
        .args(["fetch", "--locked"])
        .status()
        .is_ok_and(|s| s.success());
    assert!(fetched, "cargo fetch --locked failed");

    let mut measurements: Vec<Measurement> = PROBES
        .iter()
        .filter(|p| selected.is_empty() || selected.iter().any(|name| name == p.name))
        .flat_map(|probe| {
            [false, true].map(|release| Measurement {
                probe,
                release,
                cold: Vec::new(),
                crates_compiled: 0,
                rebuilds: Vec::new(),
                executable: PathBuf::new(),
                executable_bytes: 0,
            })
        })
        .collect();

    for round in 1..=runs {
        for m in measurements.iter_mut() {
            let target_dir = m.target_dir(&root);
            if target_dir.exists() {
                std::fs::remove_dir_all(&target_dir).expect("clear target dir");
            }
            let waited = wait_for_quiet(QUIET_LIMIT_COLD);
            let (sample, crates) = build(&root, accounting.as_ref(), m, "cold");
            println!(
                "  round {round}: {} {} cold {:.1} s wall, {:.1} s CPU, {} processes, {crates} crates \
                 (waited {waited:.0} s for quiet; other load {:.0} CPU-s, foreign rustc {})",
                m.probe.name,
                m.profile(),
                sample.wall,
                sample.cpu,
                sample.processes,
                sample.other,
                sample.foreign_rustc.map_or("?".to_string(), |n| n.to_string())
            );
            m.cold.push(sample);
            m.crates_compiled = crates;

            if round == runs {
                for i in 1..=REBUILDS {
                    wait_for_quiet(QUIET_LIMIT_REBUILD);
                    let (sample, rebuilt) = build(&root, accounting.as_ref(), m, &format!("edit-{i}"));
                    assert_eq!(rebuilt, 1, "a marker change must rebuild only the probe crate");
                    m.rebuilds.push(sample);
                }
                m.executable = target_dir
                    .join(m.profile())
                    .join(format!("{}{}", m.probe.package, std::env::consts::EXE_SUFFIX));
                m.executable_bytes = std::fs::metadata(&m.executable).map_or(0, |meta| meta.len());
            }
        }
    }

    let mut failed = false;
    for m in &measurements {
        let output = run_probe(&m.executable);
        let job_done = output.lines().any(|line| line == EXPECTED);
        let reference = output.lines().find(|line| line.starts_with("reference: "));
        let reference_ok = m.probe.features.is_empty() == reference.is_none();
        let ok = job_done && reference_ok;
        failed |= !ok;
        println!(
            "{} 5 {} {} executable prints the expected values{}",
            if ok { "PASS" } else { "FAIL" },
            m.probe.name,
            m.profile(),
            match reference {
                Some(line) => format!(" and its reference size ({line})"),
                None if ok => String::new(),
                None => format!("; got: {}", output.trim()),
            }
        );
    }

    for m in &measurements {
        let cold_wall = || m.cold.iter().map(|s| s.wall);
        let cold_cpu = || m.cold.iter().map(|s| s.cpu);
        let rebuild_wall = || m.rebuilds.iter().map(|s| s.wall);
        let rebuild_cpu = || m.rebuilds.iter().map(|s| s.cpu);
        println!(
            "RESULT 5 {} {}: cold wall best {:.1} s, median {:.1} s, CPU best {:.1} s, median {:.1} s (wall {} s, \
             CPU {} s, other load {} CPU-s, foreign rustc {}), {} crates compiled, {} processes; rebuild \
             after a one-literal edit wall median {:.2} s, CPU median {:.2} s (wall {} s, other load {} \
             CPU-s); executable {:.2} MiB ({} bytes) [{}]",
            m.probe.name,
            m.profile(),
            best(cold_wall()),
            median(cold_wall()),
            best(cold_cpu()),
            median(cold_cpu()),
            joined(cold_wall().map(|s| format!("{s:.1}"))),
            joined(cold_cpu().map(|s| format!("{s:.0}"))),
            joined(m.cold.iter().map(|s| format!("{:.0}", s.other))),
            joined(m.cold.iter().map(|s| s.foreign_rustc.map_or("?".to_string(), |n| n.to_string()))),
            m.crates_compiled,
            m.cold.last().map_or(0, |s| s.processes),
            median(rebuild_wall()),
            median(rebuild_cpu()),
            joined(rebuild_wall().map(|s| format!("{s:.2}"))),
            joined(m.rebuilds.iter().map(|s| format!("{:.0}", s.other))),
            mib(m.executable_bytes),
            m.executable_bytes,
            m.probe.what
        );
    }

    // The same numbers as a table, with the difference to the baseline probe.
    println!("RESULT 5 summary (best of the cold runs, median of the rebuilds; delta = probe minus baseline, same profile):");
    println!(
        "RESULT 5   {:<14} {:<7} {:>6} {:>10} {:>10} {:>12} {:>12} {:>11} {:>12}",
        "probe", "profile", "crates", "cold wall", "cold CPU", "CPU delta", "rebuild wall", "exe", "exe delta"
    );
    for m in &measurements {
        let baseline = measurements
            .iter()
            .find(|b| b.probe.name == "baseline" && b.release == m.release);
        let cpu = best(m.cold.iter().map(|s| s.cpu));
        let (cpu_delta, exe_delta) = match baseline {
            Some(b) => (
                format!("{:+.1} s", cpu - best(b.cold.iter().map(|s| s.cpu))),
                format!("{:+.0} KiB", (m.executable_bytes as f64 - b.executable_bytes as f64) / 1024.0),
            ),
            None => ("?".to_string(), "?".to_string()),
        };
        println!(
            "RESULT 5   {:<14} {:<7} {:>6} {:>8.1} s {:>8.1} s {:>12} {:>10.2} s {:>7.2} MiB {:>12}",
            m.probe.name,
            m.profile(),
            m.crates_compiled,
            best(m.cold.iter().map(|s| s.wall)),
            cpu,
            cpu_delta,
            median(m.rebuilds.iter().map(|s| s.wall)),
            mib(m.executable_bytes),
            exe_delta
        );
    }
    if failed {
        std::process::exit(1);
    }
}
