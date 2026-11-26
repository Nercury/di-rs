//! Route (a), `cargo metadata` flavour: the same shapes as app-toml plus `md-5` (library
//! `md5`), linked without naming any of them. The runner
//! (`cargo +stable run -p runner -- route-a`) checks `LINKED` against the manifest.
#![forbid(unsafe_code)]

include!(concat!(env!("OUT_DIR"), "/features.rs"));

fn main() {
    registry::report("app-metadata");
    for (name, kind, cfg, marked) in SCANNED {
        println!("SCANNED app=app-metadata name={name} kind={kind} cfg={cfg} marked={marked}");
    }
    println!(
        "RESULT app-metadata scan-micros={SCAN_MICROS} nested-millis={NESTED_MILLIS} nested-args=\"{NESTED_ARGS}\""
    );
    println!("RESULT app-metadata nested-stderr=\"{}\"", NESTED_STDERR.replace('\n', " | "));
}
