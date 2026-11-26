//! Build-cost probe with no dependencies, the floor for check 7. It reads
//! `DEMO_EDIT_MARKER` like every probe, so the measurement can force a rebuild.

fn main() {
    println!("{}", option_env!("DEMO_EDIT_MARKER").unwrap_or("unset"));
}
