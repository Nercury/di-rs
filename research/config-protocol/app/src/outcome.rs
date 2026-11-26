//! PASS/FAIL/RESULT lines and the paths of the fixture directories.

use std::fmt::Display;
use std::path::PathBuf;

#[derive(Default)]
pub struct Outcome {
    pub failed: bool,
}

impl Outcome {
    pub fn check(&mut self, check: u8, ok: bool, text: impl Display) {
        println!("{} {check} {text}", if ok { "PASS" } else { "FAIL" });
        self.failed |= !ok;
    }

    pub fn result(&self, check: u8, text: impl Display) {
        println!("RESULT {check} {text}");
    }

    /// PASS when `actual == expected`; FAIL shows both.
    pub fn equal<T: PartialEq + std::fmt::Debug>(
        &mut self,
        check: u8,
        what: &str,
        actual: &T,
        expected: &T,
        why: &str,
    ) {
        if actual == expected {
            self.check(check, true, format!("{what} = {actual:?}: {why}"));
        } else {
            self.check(check, false, format!("{what} = {actual:?}, expected {expected:?}: {why}"));
        }
    }
}

/// `research/config-protocol/config`, where the fixture directories live.
pub fn config_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("the app crate lives inside the workspace")
        .join("config")
}

pub fn fixture(name: &str) -> PathBuf {
    config_root().join(name)
}
