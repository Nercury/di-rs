//! Must not compile: scan-toml cannot read a registry package's manifest, so it guesses
//! `md_5` for `md-5`, whose library is `md5`.
fn main() {
    scan_toml::generate(scan_toml::Options::default());
}
