//! Prints what the build script saw and wired; the runner compares the build script's start
//! time with the time the proc macro wrote its descriptor.
#![forbid(unsafe_code)]

include!(concat!(env!("OUT_DIR"), "/wiring.rs"));

fn main() {
    println!(
        "RESULT pm-app build-script-started-us={BUILD_SCRIPT_STARTED_US} seen={} wired=[{}] dep-vars=[{}]",
        SEEN.len(),
        wire().join(","),
        DEP_VARS.join(",")
    );
}
