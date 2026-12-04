// A mod that changes the parent from inside a behaviour hook: caps the size and stars the title.
use core::{OpenWindow, Window, WindowMod};
use di::{Attach, Mod, Registry};

struct Guard {
    capped: u32,
}
struct AttachGuard;

impl<C> Mod<Window, C> for AttachGuard {
    type Child = Guard;
    fn attach(&self, _window: &mut Window, _cx: &C) -> Guard {
        Guard { capped: 0 }
    }
}

impl WindowMod for Guard {
    fn resized(&mut self, window: &mut Window) {
        if window.size.0 > 1000 {
            window.size.0 = 1000;
            self.capped += 1;
        }
        if !window.title.ends_with('*') {
            window.title.push('*');
        }
    }
}

fn register() -> Attach<Window, AttachGuard> {
    di::attach(AttachGuard)
}

fn main() {
    let registry = Registry::new().with(core::register()).with(register());
    let mut window = core::open_window(&registry, "main");
    window.resize(4000, 600);
    println!("after resize: title={:?} size={:?} capped={}", window.title, window.size, window.child::<Guard, _>().capped);
    println!("render: {}", window.render());
}
