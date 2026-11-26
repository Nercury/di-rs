//! Tells cargo about the locale directory that `i18n!` reads. A change under
//! it, including a new file, reruns this script, and a rerun makes cargo
//! recompile the crate, which expands `i18n!` again.
#![forbid(unsafe_code)]

fn main() {
    println!("cargo::rerun-if-changed=../blog/locales");
}
