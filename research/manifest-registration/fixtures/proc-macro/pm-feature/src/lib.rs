//! A feature whose descriptor comes from a proc macro attribute, expanded while this crate
//! compiles, instead of from a build script.
#![forbid(unsafe_code)]

#[pm_descriptor::provides(Log)]
pub struct ConsoleLog;

impl ConsoleLog {
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        ConsoleLog
    }

    pub fn name(&self) -> &'static str {
        "pm_feature::ConsoleLog"
    }
}
