//! The research demo: `demo <1..6|all>` runs checks, `demo scenario <name>` runs one
//! scenario as a child process (used by the checks for panics and hangs), and
//! `demo marker` prints the value of `DEMO_EDIT_MARKER` baked in at compile time
//! (the measurement in check 7 changes it to force an incremental rebuild).

mod c1_lifecycle;
mod c2_dependencies;
mod c3_system_params;
mod c4_required_hooks;
mod c5_relationships;
mod c6_bridges;

use bevy_plugins::support;

fn main() {
    support::init_logger();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let first = args.first().map(String::as_str).unwrap_or("all");
    match first {
        "scenario" => {
            let name = args.get(1).expect("scenario name");
            support::set_live_trace(true);
            let handled = c1_lifecycle::scenario(name)
                || c2_dependencies::scenario(name)
                || c3_system_params::scenario(name)
                || c4_required_hooks::scenario(name);
            if !handled {
                eprintln!("unknown scenario {name}");
                std::process::exit(2);
            }
        }
        "marker" => println!("{}", option_env!("DEMO_EDIT_MARKER").unwrap_or("unset")),
        "1" => c1_lifecycle::run(),
        "2" => c2_dependencies::run(),
        "3" => c3_system_params::run(),
        "4" => c4_required_hooks::run(),
        "5" => c5_relationships::run(),
        "6" => c6_bridges::run(),
        "all" => {
            c1_lifecycle::run();
            c2_dependencies::run();
            c3_system_params::run();
            c4_required_hooks::run();
            c5_relationships::run();
            c6_bridges::run();
        }
        other => {
            eprintln!("usage: demo <1|2|3|4|5|6|all>, got {other}");
            std::process::exit(2);
        }
    }
}
