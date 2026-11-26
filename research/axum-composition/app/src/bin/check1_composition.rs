//! Check 1: composition options, glue lines, state clones per request. See the `app` crate docs.

use std::process::ExitCode;

fn main() -> ExitCode {
    let mut report = app::report::Report::default();
    app::checks::check1::run(&mut report);
    report.exit_code()
}
