//! Check 2: missing state at compile time vs missing Extension at request time. See the `app` crate docs.

use std::process::ExitCode;

fn main() -> ExitCode {
    let mut report = app::report::Report::default();
    app::checks::check2::run(&mut report);
    report.exit_code()
}
