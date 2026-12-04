//! Must not compile: an app whose constructors may fail (`Builder<AppError>`) with the scenario's
//! mod crates as written (`fn register(builder: &mut di::Builder)`).
#[derive(Debug)]
struct AppError;

fn main() {
    let mut builder = di::Builder::<AppError>::fallible();
    mod_theme::register(&mut builder);
    let registry = builder.build();
    let _ = core::open_window(registry.cx(), "main");
}
