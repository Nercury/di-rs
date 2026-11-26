//! Route (a), Cargo.toml flavour: the binary links every active normal dependency listed in
//! Cargo.toml without naming any of them; `include!` below is the only line involved. The
//! runner (`cargo +stable run -p runner -- route-a`) compares what this prints with the
//! manifest; `LINKED` is what the linker actually kept.
#![forbid(unsafe_code)]

include!(concat!(env!("OUT_DIR"), "/features.rs"));

fn main() {
    registry::report("app-toml");
    for (name, table, cfg, how, marked) in SCANNED {
        println!("SCANNED app=app-toml name={name} table={table} cfg={cfg} marked={marked} how=\"{how}\"");
    }
    for (key, why) in SKIPPED {
        println!("SKIPPED app=app-toml key={key} why=\"{why}\"");
    }
    println!("RESULT app-toml feature-env=[{}]", FEATURE_ENV.join(","));
    println!("RESULT app-toml scan-micros={SCAN_MICROS}");
}
