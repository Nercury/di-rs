//! 1 MiB through rust-embed.
#[derive(rust_embed::RustEmbed)]
#[folder = "$OUT_DIR/big/"]
struct Big;

fn main() {
    let name = std::hint::black_box("big.bin");
    println!(
        "{}",
        Big::get(name).map_or(0, |f| size_probe::checksum(&f.data))
    );
}
