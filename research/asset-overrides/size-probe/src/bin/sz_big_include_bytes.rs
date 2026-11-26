//! 1 MiB through include_bytes!.
static BIG: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/big/big.bin"));

fn main() {
    println!("{}", size_probe::checksum(std::hint::black_box(BIG)));
}
