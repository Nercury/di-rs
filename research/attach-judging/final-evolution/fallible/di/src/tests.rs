//! The unit tests of the build under test (research/attach/di/src/tests.rs) reach private items
//! whose shapes this copy changed, so they do not compile here. The behaviour tests, which use
//! the public API, run against this copy unchanged (see Cargo.toml).
