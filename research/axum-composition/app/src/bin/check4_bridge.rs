//! Check 4: the users->audit bridge four ways and their costs. See the `app` crate docs.

use std::process::ExitCode;

fn main() -> ExitCode {
    let mut report = app::report::Report::default();
    app::checks::check4::run(&mut report);
    report.exit_code()
}
