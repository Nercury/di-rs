//! Not a mistake: a parent type that was not designed for mods (`String`), given a patch point by
//! a crate that neither defines the type nor knows the mods. The same probe the earlier author
//! judge ran on the candidates.

use di::{Builder, Scope};

/// The "ext" crate: behaviour for scopes of `String`, and the event mods can hook.
mod ext {
    use di::{Cx, EventMut, Scope};

    pub enum Shout {}

    impl EventMut for Shout {
        type Parent = String;
        type Args<'a> = ShoutArgs<'a>;
    }

    pub struct ShoutArgs<'a> {
        pub out: &'a mut String,
    }

    pub trait ShoutOps {
        fn shout(&mut self, cx: Cx<'_>) -> String;
    }

    impl ShoutOps for Scope<String> {
        fn shout(&mut self, cx: Cx<'_>) -> String {
            let mut out = self.to_uppercase();
            self.emit_mut::<Shout>(cx, &mut ShoutArgs { out: &mut out });
            out
        }
    }
}

/// The "mod" crate: a stateful mod of `String`.
mod counter {
    use super::ext::Shout;

    pub struct Shouts(pub u32);

    pub fn register(builder: &mut di::Builder) {
        builder
            .attach(|_, text: &mut String| {
                text.push('!'); // patch at creation
                Shouts(0)
            })
            .on_mut::<Shout>(|_, _, shouts, shout| {
                shouts.0 += 1;
                shout.out.push_str(&format!(" (x{})", shouts.0));
            });
    }
}

fn main() {
    use ext::ShoutOps;
    let mut builder = Builder::new();
    counter::register(&mut builder);
    let registry = builder.build();
    let cx = registry.cx();
    let mut text: Scope<String> = cx.create(String::from("hello"));
    println!("{}", text.shout(cx));
    println!("{}", text.shout(cx));
    println!("OUTCOME works: a third crate added the patch point, the mod keeps plain state");
}
