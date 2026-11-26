//! Contrast for i_must_use_uninhabited: the same calls with an inhabited error type are flagged
//! by `unused_must_use` (denied here, so the compile fails).
//@ type: lib
//@ stable: error "unused `Result` that must be used"
//@ nightly: error "unused `Result` that must be used"

#![deny(unused_must_use)]

pub struct Registry;

pub struct RegisterError;

impl Registry {
    pub fn register(&mut self) -> Result<(), RegisterError> {
        Ok(())
    }
}

pub fn caller(registry: &mut Registry) {
    registry.register();
}
