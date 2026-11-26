//! Must not compile: linkme checks each element's type against the slice element type.
use kernel::LINKME_ITEMS;
use linkme::distributed_slice;

#[distributed_slice(LINKME_ITEMS)]
static WRONG: &str = "not a kernel::Item";

fn main() {}
