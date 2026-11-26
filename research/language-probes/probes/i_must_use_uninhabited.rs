//! Error-optional APIs returning `Result<T, !>` do not burden callers with `unused_must_use`:
//! since 1.92 (`Result<(), Uninhabited>`) and 1.97 (`Result<T, Uninhabited>` treated like `T`)
//! the lint ignores results whose error type is uninhabited. The probe denies the lint, so any
//! warning would fail the compile; the contrast with an inhabited error type is i_must_use_contrast.
//@ type: lib
//@ stable: ok
//@ nightly: ok

#![deny(unused_must_use)]

pub struct Registry;

impl Registry {
    pub fn register(&mut self) -> Result<(), !> {
        Ok(())
    }

    pub fn register_counted(&mut self) -> Result<usize, !> {
        Ok(1)
    }
}

pub fn caller(registry: &mut Registry) {
    registry.register();
    registry.register_counted();
}
