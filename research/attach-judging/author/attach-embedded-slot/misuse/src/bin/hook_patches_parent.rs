// A mod that changes the parent from inside a behaviour hook: caps the size and stars the title.
use di::Registry;
use editor_core::{Window, WindowBody, WindowMod, open_window};

struct Guard {
    capped: u32,
}

impl WindowMod for Guard {
    fn on_resize(&mut self, window: &mut WindowBody<'_>, _from: (u32, u32)) {
        if window.size.0 > 1000 {
            window.size.0 = 1000;
            self.capped += 1;
        }
        if !window.title.ends_with('*') {
            window.title.push('*');
        }
    }
}

fn main() {
    let mut registry = Registry::new();
    registry.attach(|_, _: &mut Window| Guard { capped: 0 });
    let mut window = open_window(&registry, "main");
    window.resize(4000, 600);
    println!("after resize: title={:?} size={:?} capped={:?}", window.title, window.size, window.get_mod::<Guard>().map(|g| g.capped));
    println!("render: {}", window.render());
}
