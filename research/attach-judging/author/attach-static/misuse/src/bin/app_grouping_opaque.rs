// The same grouping with the group's type hidden behind `impl Trait`.
use core::{OpenWindow, Sink};
use di::{Register, Registry};

fn ui<S, I>(sink: &Sink) -> impl Register<S, I>
where
    (di::Attach<core::Window, mod_theme::DarkTheme>, di::Attach<core::Window, mod_logger::Logger>): Register<S, I>,
{
    (mod_theme::register(), mod_logger::register(Some(sink.clone())))
}

fn main() {
    let sink = Sink::default();
    let registry = Registry::new().with(core::register()).with(ui(&sink));
    let window = core::open_window(&registry, "main");
    println!("{}", window.render());
}
