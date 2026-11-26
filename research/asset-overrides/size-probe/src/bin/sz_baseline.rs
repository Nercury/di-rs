//! Baseline: checksums and prints a short literal, embeds no asset.
fn main() {
    println!(
        "{}",
        size_probe::checksum(std::hint::black_box(b"baseline"))
    );
}
