//! Measurement pitfall kept on purpose: 1 MiB through rust-embed, but only
//! the length is used. The optimiser keeps the constant length and the
//! linker drops the data, so this binary is baseline-sized.
#[derive(rust_embed::RustEmbed)]
#[folder = "$OUT_DIR/big/"]
struct Big;

fn main() {
    let name = std::hint::black_box("big.bin");
    println!("{}", Big::get(name).map_or(0, |f| f.data.len()));
}
