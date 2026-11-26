//! A pack without `links`. It receives b-queue's descriptor (it is a direct dependent) but
//! cannot pass anything on. It also sleeps, standing in for a slow build script, so the
//! runner can see that the app's build script does not wait for a build script of a direct
//! dependency that has no `links`.
use std::time::{Duration, SystemTime, UNIX_EPOCH};

fn now_micros() -> u128 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_micros()).unwrap_or(0)
}

fn main() {
    let started = now_micros();
    println!("cargo::rerun-if-changed=build.rs");
    let saw = std::env::var("DEP_DI_B_QUEUE_DI_DESCRIPTOR").is_ok();
    std::thread::sleep(Duration::from_millis(2000));
    // Measurement scaffolding: the runner reads these from cargo's JSON messages.
    println!("cargo::rustc-env=DI_SAW_QUEUE_DESCRIPTOR={saw}");
    println!("cargo::rustc-env=DI_BUILD_SCRIPT_STARTED_US={started}");
    println!("cargo::rustc-env=DI_BUILD_SCRIPT_FINISHED_US={}", now_micros());
}
