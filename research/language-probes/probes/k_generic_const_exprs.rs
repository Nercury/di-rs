//! Computing with const generic parameters in types (`Slots<{ N + 1 }>`, e.g. a builder that
//! counts registrations at the type level) is rejected on stable; nightly needs the incomplete
//! `generic_const_exprs` and a `where [(); N + 1]:` bound. Nightly 1.102 runs the next-generation
//! trait solver globally by default and falls back to the old solver for crates using this gate.
//@ type: lib
//@ stable: error "generic parameters may not be used in const operations"
//@ nightly: error "generic parameters may not be used in const operations"
//@ nightly+gate: ok "the feature `generic_const_exprs` is incomplete" "`feature(generic_const_exprs)` is not supported with the next-generation trait solver"

#![cfg_attr(nightly_probe, feature(generic_const_exprs))]

pub struct Slots<const N: usize>;

impl<const N: usize> Slots<N> {
    pub fn push(self) -> Slots<{ N + 1 }>
    where
        [(); N + 1]:,
    {
        Slots
    }
}

pub fn two() -> Slots<2> {
    Slots::<0>.push().push()
}
