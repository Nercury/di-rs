//! Control for the route (b) apps that must not compile: b-mail gets the `Log` that b-log
//! provides, in the order the generated `wire()` chose.
#![forbid(unsafe_code)]

include!(concat!(env!("OUT_DIR"), "/wiring.rs"));

fn main() {
    let services = wire();
    println!("RESULT app-b-pair wired=[{}] log=[{}]", WIRED.join(","), services.b_log.lines().join(" | "));
}
