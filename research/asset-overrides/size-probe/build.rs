//! Writes a deterministic, incompressible 1 MiB file into OUT_DIR/big/ for
//! the per-byte cost measurement. It starts with a marker so the probe can
//! count how many copies end up in each binary.

use std::path::PathBuf;

fn main() {
    let dir = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("big");
    std::fs::create_dir_all(&dir).unwrap();
    let mut data = b"MARKER:big-asset".to_vec();
    let mut x: u64 = 0x9E37_79B9_7F4A_7C15;
    while data.len() < 1 << 20 {
        // xorshift64: cheap pseudo-random bytes that no compressor shrinks.
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        data.extend_from_slice(&x.to_le_bytes());
    }
    data.truncate(1 << 20);
    std::fs::write(dir.join("big.bin"), data).unwrap();
    println!("cargo::rerun-if-changed=build.rs");
}
