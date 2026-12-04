// A parent type that was not designed for mods (`String`), given a patch point by a crate that
// neither defines the type nor knows the mods.
use di::{Registry, Scope};

// "ext" crate: defines behaviour for scopes of String, and the event mods can hook.
mod ext {
    use di::Scope;
    pub struct Shout {
        pub out: String,
    }
    pub trait ShoutOps {
        fn shout(&mut self) -> String;
    }
    impl ShoutOps for Scope<String> {
        fn shout(&mut self) -> String {
            let mut event = Shout { out: self.to_uppercase() };
            self.emit(&mut event);
            event.out
        }
    }
}

// "mod" crate: a stateful mod of String.
mod counter {
    use super::ext::Shout;
    pub struct Shouts(pub u32);
    pub fn register(registry: &mut di::Registry) {
        registry.attach(|_, text: &mut String| {
            text.push('!'); // patch at creation
            Shouts(0)
        })
        .on(|_, shouts, shout: &mut Shout| {
            shouts.0 += 1;
            shout.out.push_str(&format!(" (x{})", shouts.0));
        });
    }
}

fn main() {
    use ext::ShoutOps;
    let mut registry = Registry::new();
    counter::register(&mut registry);
    let mut text: Scope<String> = registry.create(String::from("hello"));
    println!("{}", text.shout());
    println!("{}", text.shout());
}
