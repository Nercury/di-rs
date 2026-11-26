//! Check 2, why raw slice order differs from declaration order even inside
//! one crate: four statics registered into `hooks_core::CONTRIBUTIONS`,
//! declared as ZZ, AAA, B, A.
//!
//! rustc emits a crate's statics sorted by mangled symbol name (visible in
//! `--emit=llvm-ir`), and v0 mangling puts a length prefix before every
//! identifier (`...1A`, `1B`, `2ZZ`, `3AAA`). The linker keeps that order, so
//! the slice reads `A B ZZ AAA`: neither declaration order nor alphabetical
//! order, and renaming a static reorders the slice.
//!
//! The slice is declared in another crate on purpose: elements registered in
//! the declaring crate expand through a macro local to it, and
//! `#![forbid(unsafe_code)]` then rejects linkme's `link_section` attribute.
#![forbid(unsafe_code)]

use hooks_core::Contribution;
use linkme::distributed_slice;

const fn probe(name: &'static str) -> Contribution {
    Contribution {
        feature: "probe",
        hook: "probe",
        name,
        priority: 0,
        template: "",
    }
}

#[distributed_slice(hooks_core::CONTRIBUTIONS)]
static ZZ: Contribution = probe("ZZ");
#[distributed_slice(hooks_core::CONTRIBUTIONS)]
static AAA: Contribution = probe("AAA");
#[distributed_slice(hooks_core::CONTRIBUTIONS)]
static B: Contribution = probe("B");
#[distributed_slice(hooks_core::CONTRIBUTIONS)]
static A: Contribution = probe("A");

fn main() {
    let raw: Vec<&str> = hooks_core::CONTRIBUTIONS
        .iter()
        .filter(|c| c.feature == "probe")
        .map(|c| c.name)
        .collect();
    println!("ORDER symbol_order raw={}", raw.join(" "));
}
