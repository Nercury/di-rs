//! Must not compile: under `#![forbid(unsafe_code)]`, an element registered in the same crate
//! that declares the slice. The element expands through the slice's companion macro_rules,
//! which is local here, so the `#[unsafe(link_section)]` it emits counts as this crate's code.
//! (feature-a-linkme registers into kernel's slice under the same forbid and compiles.)
#![forbid(unsafe_code)]

use linkme::distributed_slice;

#[distributed_slice]
pub static NUMBERS: [u32];

#[distributed_slice(NUMBERS)]
static ONE: u32 = 1;

fn main() {
    println!("{}", NUMBERS.len());
}
