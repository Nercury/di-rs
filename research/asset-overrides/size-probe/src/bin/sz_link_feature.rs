//! Links feature-blog but uses only a &str constant from it. Its linkme
//! registrations are #[used] statics, so linking the crate brings them in;
//! its rust-embed and include_dir data are ordinary items and get stripped.
fn main() {
    println!(
        "{}",
        size_probe::checksum(std::hint::black_box(feature_blog::NAME).as_bytes())
    );
}
