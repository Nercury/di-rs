// A mod crate registers one mod per configured segment, in a loop.
use mod_statusbar::StatusBar;

pub fn register(registry: &mut di::Registry, segments: &[&'static str]) {
    for &segment in segments {
        registry.patch(move |_, bar: &mut StatusBar| bar.segments.push(segment.to_string()));
    }
}

fn main() {
    let mut registry = di::Registry::new();
    register(&mut registry, &["ln", "col"]);
    let bar = registry.create(StatusBar::new(None));
    println!("registered; segments: {:?}", bar.segments);
}
