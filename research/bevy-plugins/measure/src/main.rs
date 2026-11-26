//! Check 7: build cost as a pay-for-what-you-use data point. For each probe and profile it
//! measures, in a fresh target directory under `target/measure/`:
//!
//! - cold `cargo +stable build` (registry sources already downloaded, no artifacts): wall
//!   time, CPU time of cargo and every compiler process, and the number of crates compiled,
//! - rebuild after a one-literal change, made by changing `DEMO_EDIT_MARKER`, which every
//!   probe reads with `option_env!` (cargo tracks it and recompiles only that crate),
//! - executable size.
//!
//! Other builds running on the same machine inflate wall-clock times, so every cold build
//! is repeated `COLD_RUNS` times in interleaved rounds (each probe and profile once per
//! round, so drift hits all of them alike). The report gives the best wall time (least
//! disturbed), the median wall time, the median CPU time (much less sensitive to other
//! load than wall time), and the number of `rustc` processes from other builds seen around
//! each sample. Rebuilds are measured after the last cold build.
//!
//! Usage: `cargo +stable run -p measure --release [-- <probe name>...]`, where the names
//! are baseline, ecs, app, app-default and demo (default: all).

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

struct Probe {
    name: &'static str,
    package: &'static str,
    bin: &'static str,
    features: &'static str,
    what: &'static str,
}

const PROBES: &[Probe] = &[
    Probe {
        name: "baseline",
        package: "probe-baseline",
        bin: "probe-baseline",
        features: "",
        what: "hello world, no dependencies",
    },
    Probe {
        name: "ecs",
        package: "probe-ecs",
        bin: "probe-ecs",
        features: "",
        what: "bevy_ecs only, default features off (std)",
    },
    Probe {
        name: "app",
        package: "probe-app",
        bin: "probe-app",
        features: "",
        what: "bevy_app + bevy_ecs, default features off (std)",
    },
    Probe {
        name: "app-default",
        package: "probe-app",
        bin: "probe-app",
        features: "bevy-default",
        what: "same code as app, default features on",
    },
    Probe {
        name: "demo",
        package: "bevy-plugins",
        bin: "demo",
        features: "",
        what: "the research demo (checks 1-6), default features",
    },
];

const COLD_RUNS: usize = 3;
const REBUILDS: usize = 3;

/// Measurement scaffolding, and the only unsafe code in this build: a Windows job object
/// that contains this process. Every cargo and rustc process started from here inherits
/// the job, so the job's total user + kernel time, read before and after a build, is the
/// CPU cost of that build.
#[cfg(windows)]
mod cpu_time {
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOBOBJECT_BASIC_ACCOUNTING_INFORMATION,
        JobObjectBasicAccountingInformation, QueryInformationJobObject,
    };
    use windows_sys::Win32::System::Threading::GetCurrentProcess;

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

        /// User + kernel time of all processes that have run in the job, in seconds.
        pub fn cpu_seconds(&self) -> f64 {
            // SAFETY: the struct is plain data, so all-zero is a valid value, and the
            // buffer pointer and size describe exactly that struct.
            let mut info: JOBOBJECT_BASIC_ACCOUNTING_INFORMATION = unsafe { std::mem::zeroed() };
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
                return f64::NAN;
            }
            (info.TotalUserTime + info.TotalKernelTime) as f64 / 10_000_000.0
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

    impl Accounting {
        pub fn start() -> Option<Accounting> {
            None
        }

        pub fn cpu_seconds(&self) -> f64 {
            f64::NAN
        }
    }
}

/// One timed build.
struct Sample {
    wall: f64,
    cpu: f64,
    foreign_rustc: Option<usize>,
}

/// Everything measured for one probe in one profile.
struct Measurement<'a> {
    probe: &'a Probe,
    release: bool,
    cold: Vec<Sample>,
    crates_compiled: usize,
    rebuilds: Vec<Sample>,
    executable_bytes: u64,
}

impl Measurement<'_> {
    fn profile(&self) -> &'static str {
        if self.release { "release" } else { "debug" }
    }

    fn target_dir(&self, root: &Path) -> PathBuf {
        root.join("target")
            .join("measure")
            .join(format!("{}-{}", self.probe.name, self.profile()))
    }
}

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("measure lives inside the workspace")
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

/// Runs one build and returns its sample and the number of crates cargo compiled.
fn build(
    root: &Path,
    accounting: Option<&cpu_time::Accounting>,
    m: &Measurement,
    marker: &str,
) -> (Sample, usize) {
    let mut command = Command::new("cargo");
    command
        .current_dir(root)
        .args(["+stable", "build", "-p", m.probe.package, "--bin", m.probe.bin])
        .arg("--target-dir")
        .arg(m.target_dir(root))
        .env("DEMO_EDIT_MARKER", marker)
        .env_remove("CARGO_TARGET_DIR")
        .env_remove("RUSTFLAGS")
        .env_remove("CARGO_ENCODED_RUSTFLAGS");
    if m.release {
        command.arg("--release");
    }
    if !m.probe.features.is_empty() {
        command.args(["--features", m.probe.features]);
    }
    let before = foreign_rustc();
    let cpu_before = accounting.map_or(f64::NAN, |a| a.cpu_seconds());
    let started = Instant::now();
    let output = command.output().expect("run cargo");
    let wall = started.elapsed().as_secs_f64();
    let cpu = accounting.map_or(f64::NAN, |a| a.cpu_seconds()) - cpu_before;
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
    let sample = Sample {
        wall,
        cpu,
        foreign_rustc,
    };
    (sample, crates_compiled)
}

fn best(values: impl Iterator<Item = f64>) -> f64 {
    values.fold(f64::INFINITY, f64::min)
}

fn median(values: impl Iterator<Item = f64>) -> f64 {
    let mut values: Vec<f64> = values.collect();
    values.sort_by(|a, b| a.partial_cmp(b).unwrap());
    values[values.len() / 2]
}

fn joined(values: impl Iterator<Item = String>) -> String {
    values.collect::<Vec<_>>().join("/")
}

fn main() {
    let root = workspace_root();
    let selected: Vec<String> = std::env::args().skip(1).collect();
    let accounting = cpu_time::Accounting::start();
    let rustc = Command::new("rustc")
        .args(["+stable", "--version"])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default();
    println!(
        "measuring with {rustc}, {} logical CPUs, {COLD_RUNS} interleaved cold rounds, \
         {REBUILDS} rebuilds after the last round, CPU accounting {}",
        std::thread::available_parallelism().map_or(0, |n| n.get()),
        if accounting.is_some() { "on" } else { "unavailable" }
    );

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
                executable_bytes: 0,
            })
        })
        .collect();

    for round in 1..=COLD_RUNS {
        for m in measurements.iter_mut() {
            let target_dir = m.target_dir(&root);
            if target_dir.exists() {
                std::fs::remove_dir_all(&target_dir).expect("clear target dir");
            }
            let (sample, crates) = build(&root, accounting.as_ref(), m, "cold");
            println!(
                "  round {round}: {} {} cold {:.1} s wall, {:.1} s CPU (foreign rustc: {})",
                m.probe.name,
                m.profile(),
                sample.wall,
                sample.cpu,
                sample.foreign_rustc.map_or("?".to_string(), |n| n.to_string())
            );
            m.cold.push(sample);
            m.crates_compiled = crates;

            if round == COLD_RUNS {
                for i in 1..=REBUILDS {
                    let (sample, _) = build(&root, accounting.as_ref(), m, &format!("edit-{i}"));
                    m.rebuilds.push(sample);
                }
                let exe = target_dir
                    .join(m.profile())
                    .join(format!("{}{}", m.probe.bin, std::env::consts::EXE_SUFFIX));
                m.executable_bytes = std::fs::metadata(&exe).map_or(0, |meta| meta.len());
            }
        }
    }

    for m in &measurements {
        let cold_wall = || m.cold.iter().map(|s| s.wall);
        let cold_cpu = || m.cold.iter().map(|s| s.cpu);
        let rebuild_wall = || m.rebuilds.iter().map(|s| s.wall);
        let rebuild_cpu = || m.rebuilds.iter().map(|s| s.cpu);
        println!(
            "RESULT 7 {} {}: cold wall best {:.1} s, median {:.1} s, CPU median {:.1} s \
             (wall {} s, CPU {} s, foreign rustc {}), {} crates compiled; rebuild after a \
             one-literal edit wall median {:.2} s, CPU median {:.2} s (wall {} s); executable \
             {:.2} MiB ({} bytes) [{}]",
            m.probe.name,
            m.profile(),
            best(cold_wall()),
            median(cold_wall()),
            median(cold_cpu()),
            joined(cold_wall().map(|s| format!("{s:.1}"))),
            joined(cold_cpu().map(|s| format!("{s:.0}"))),
            joined(m.cold.iter().map(|s| s.foreign_rustc.map_or("?".to_string(), |n| n.to_string()))),
            m.crates_compiled,
            median(rebuild_wall()),
            median(rebuild_cpu()),
            joined(rebuild_wall().map(|s| format!("{s:.2}"))),
            m.executable_bytes as f64 / (1024.0 * 1024.0),
            m.executable_bytes,
            m.probe.what
        );
    }
}
