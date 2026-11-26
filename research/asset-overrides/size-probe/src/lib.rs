//! Binary-size probes, one binary per mechanism (see `src/bin`).
//!
//! Every binary feeds the embedded bytes through [`checksum`]. Printing only
//! a length is not enough: with a single entry, LLVM can see that only the
//! length field of rust-embed's or include_dir's table is read, drop the
//! pointer and let the linker discard the whole file (measured: +512 bytes
//! for a 1 MiB file, `sz_big_rust_embed_len_only`).

/// Reads every byte, so the data has to be present in the binary.
pub fn checksum(bytes: &[u8]) -> u32 {
    bytes.iter().fold(0u32, |acc, b| {
        acc.wrapping_mul(31).wrapping_add(u32::from(*b))
    })
}
