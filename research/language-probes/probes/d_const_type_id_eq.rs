//! Comparing `TypeId`s in const context (e.g. to reject a duplicate registration at compile
//! time) needs `const PartialEq for TypeId`, which is unstable (`const_cmp`, `const_trait_impl`),
//! even though `TypeId::of` itself is const-stable.
//@ type: lib
//@ stable: error[E0658] "cannot call conditionally-const operator in constant functions" "`PartialEq` is not yet stable as a const trait"
//@ nightly: error[E0658] "cannot call conditionally-const operator in constant functions" "`PartialEq` is not yet stable as a const trait"
//@ nightly+gate: ok

#![cfg_attr(nightly_probe, feature(const_trait_impl, const_cmp))]

use std::any::TypeId;

pub const fn contains<T: 'static>(keys: &[TypeId]) -> bool {
    let mut i = 0;
    while i < keys.len() {
        if keys[i] == TypeId::of::<T>() {
            return true;
        }
        i += 1;
    }
    false
}

const KEYS: [TypeId; 2] = [TypeId::of::<u32>(), TypeId::of::<String>()];
const _: () = assert!(contains::<u32>(&KEYS));
const _: () = assert!(!contains::<u64>(&KEYS));
