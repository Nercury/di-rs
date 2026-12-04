//! App author: a mod crate's registration is run after the registry was locked.

use di::Registry;

#[cfg(not(feature = "late_registration"))]
pub fn assemble() -> Registry {
    let mut builder = di::Builder::new();
    mod_theme::register(&mut builder);
    mod_logger::register(&mut builder, None);
    builder.build()
}

#[cfg(feature = "late_registration")]
pub fn assemble() -> Registry {
    let mut builder = di::Builder::new();
    mod_theme::register(&mut builder);
    let mut registry = builder.build();
    mod_logger::register(&mut registry, None);
    registry
}
