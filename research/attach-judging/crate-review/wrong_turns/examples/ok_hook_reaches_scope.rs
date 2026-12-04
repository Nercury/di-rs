//! Docs against behaviour. The crate docs say, under Guarantees: "A hook gets the parent and
//! its own child but never the scope, so it cannot emit on the scope that is calling it", and
//! under the mod crate's role: "it cannot read the child of another mod and cannot emit on its
//! own parent".
//!
//! That holds for what `di` hands to a hook. It does not hold for a shared event whose
//! arguments lend the scope: `&Scope` is free to be lent twice. Has to compile and run.
use std::cell::Cell;

use di::{Builder, Event, Scope};
use wrong_turns::Window;

/// A shared event whose arguments carry the scope it is emitted on.
struct Paint;

impl Event for Paint {
    type Parent = Window;
    type Args<'a> = PaintArgs<'a>;
}

struct PaintArgs<'a> {
    scope: &'a Scope<Window>,
    rounds: u32,
}

struct Painter {
    paints: Cell<u32>,
}

struct Secret(u32);

fn main() {
    let mut builder = Builder::new();
    builder.attach(|_, _: &mut Window| Secret(42));
    builder
        .attach(|_, _: &mut Window| Painter {
            paints: Cell::new(0),
        })
        .on::<Paint>(|cx, _, painter, args| {
            painter.paints.set(painter.paints.get() + 1);
            // The child of another mod, read from inside a hook.
            assert_eq!(Scope::child::<Secret>(args.scope).map(|s| s.0), Some(42));
            // An emit on the scope that is calling this hook.
            if args.rounds > 0 {
                let mut again = PaintArgs {
                    scope: args.scope,
                    rounds: args.rounds - 1,
                };
                cx.emit::<Paint>(args.scope, &mut again);
            }
        });
    let registry = builder.build();
    let cx = registry.cx();

    let window = cx.create(Window::new("main"));
    cx.emit::<Paint>(
        &window,
        &mut PaintArgs {
            scope: &window,
            rounds: 3,
        },
    );
    let paints = Scope::child::<Painter>(&window).unwrap().paints.get();
    assert_eq!(paints, 4);
    println!("a hook emitted on the scope that was calling it: {paints} runs of one hook");
}
