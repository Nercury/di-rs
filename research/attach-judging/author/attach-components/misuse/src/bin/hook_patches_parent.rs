// A mod that changes the parent from inside a behaviour hook: caps the size and stars the title.
use di::Registry;
use editor_core::{Render, Resized, Window, WindowOps, open_window};

struct Guard {
    capped: u32,
}

fn main() {
    let mut registry = Registry::new();
    registry
        .attach(|_, _: &mut Window| Guard { capped: 0 })
        .on(|window, guard, resized: &mut Resized| {
            if resized.to.0 > 1000 {
                window.size.0 = 1000;
                guard.capped += 1;
            }
            if !window.title.ends_with('*') {
                window.title.push('*');
            }
        })
        .on(|window, _guard, _: &mut Render| {
            // a hook may even change the parent while it renders
            window.title.truncate(window.title.trim_end_matches('*').len());
        });
    let mut window = open_window(&registry, "main");
    window.resize(4000, 600);
    println!("after resize: title={:?} size={:?} capped={:?}", window.title, window.size, window.get::<Guard>().map(|g| g.capped));
    println!("render: {}", window.render());
    println!("after render: title={:?}", window.title);
}
