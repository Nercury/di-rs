//! Check 5: async and fallible state construction before the router exists. See the `app` crate docs.

use std::process::ExitCode;

fn main() -> ExitCode {
    let mut report = app::report::Report::default();
    app::checks::check5::run(&mut report);
    report.exit_code()
}
