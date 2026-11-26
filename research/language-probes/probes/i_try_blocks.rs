//! `try` blocks (scoping `?` to a block instead of the whole function, handy when a constructor
//! wants to map several fallible steps to one error) are unstable (`try_blocks`).
//@ type: lib
//@ stable: error[E0658] "`try` expression is experimental"
//@ nightly: error[E0658] "`try` expression is experimental"
//@ nightly+gate: ok

#![cfg_attr(nightly_probe, feature(try_blocks))]

use std::num::ParseIntError;

pub fn parse_pair(a: &str, b: &str) -> Result<(u32, u32), ParseIntError> {
    let pair: Result<(u32, u32), ParseIntError> = try { (a.parse()?, b.parse()?) };
    pair
}
