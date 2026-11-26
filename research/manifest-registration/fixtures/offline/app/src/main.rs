//! Prints how the nested `cargo metadata` was invoked, how long it took and what it printed
//! on stderr (downloads show up there).
#![forbid(unsafe_code)]

include!(concat!(env!("OUT_DIR"), "/features.rs"));

fn main() {
    println!(
        "RESULT offline-app nested-millis={NESTED_MILLIS} entries={} args=\"{NESTED_ARGS}\" stderr=\"{}\"",
        SCANNED.len(),
        NESTED_STDERR.replace('\n', " | ")
    );
}
