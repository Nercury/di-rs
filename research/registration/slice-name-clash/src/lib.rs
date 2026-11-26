//! A second, unrelated crate that also declares a linkme slice named `S00` (as many-slices
//! does), standing in for two independent kernels that picked the same extension-point name.

use linkme::distributed_slice;

#[distributed_slice]
pub static S00: [u32];

#[distributed_slice(S00)]
static CLASH: u32 = 2;

pub fn total() -> usize {
    S00.len()
}
