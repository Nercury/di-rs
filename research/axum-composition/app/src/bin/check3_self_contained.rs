//! Check 3: self-contained feature routers, shared pool, path conflicts. See the `app` crate docs.

use std::process::ExitCode;

fn main() -> ExitCode {
    let mut report = app::report::Report::default();
    app::checks::check3::run(&mut report);
    report.exit_code()
}
