//! 1 MiB through a linkme distributed slice.
use linkme::distributed_slice;

#[distributed_slice]
static FILES: [&'static [u8]];

#[distributed_slice(FILES)]
static BIG: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/big/big.bin"));

fn main() {
    println!(
        "{}",
        FILES
            .iter()
            .map(|f| size_probe::checksum(f))
            .fold(0, u32::wrapping_add)
    );
}
