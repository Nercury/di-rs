//! Control for route (a): every feature is listed in Cargo.toml but none is named in code,
//! so rustc never passes them to the linker and `LINKED` stays empty.
#![forbid(unsafe_code)]

fn main() {
    registry::report("app-unlisted");
}
