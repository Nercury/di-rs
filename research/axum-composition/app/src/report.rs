//! One output line per check: `PASS` / `FAIL` for assertions, `RESULT` for measurements.

use std::fmt::Display;
use std::process::ExitCode;

#[derive(Default)]
pub struct Report {
    failures: Vec<String>,
}

impl Report {
    pub fn check(&mut self, id: &str, ok: bool, detail: impl Display) {
        if ok {
            println!("PASS {id}: {detail}");
        } else {
            println!("FAIL {id}: {detail}");
            self.failures.push(id.to_owned());
        }
    }

    pub fn result(&mut self, id: &str, detail: impl Display) {
        println!("RESULT {id}: {detail}");
    }

    pub fn failures(&self) -> &[String] {
        &self.failures
    }

    pub fn exit_code(&self) -> ExitCode {
        if self.failures.is_empty() {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        }
    }
}
