//! `defects`: runs the runtime checks of this research build; the crate docs of
//! `legacy_0_2_defects` describe each check and its command.
//!
//! Usage: `defects [all|check1|check2|check3|check4|check5|check6]`.

use legacy_0_2_defects::{checks, harness};

fn main() {
    harness::install_panic_hook();
    let which = std::env::args().nth(1).unwrap_or_else(|| "all".to_string());
    match which.as_str() {
        "all" => checks::ALL.iter().for_each(|(_, run)| run()),
        // Internal: the child process of check 5's abort case.
        "abort-child" => checks::check5_panics::abort_child(),
        name => match checks::ALL.iter().find(|(n, _)| *n == name) {
            Some((_, run)) => run(),
            None => {
                let names: Vec<&str> = checks::ALL.iter().map(|(n, _)| *n).collect();
                eprintln!("unknown check {name:?}; expected all or one of {names:?}");
                std::process::exit(2);
            }
        },
    }
}
