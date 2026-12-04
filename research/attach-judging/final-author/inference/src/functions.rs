//! Constructors and hooks that are not closures written in the call: functions, associated
//! functions, one function for two events, boxed closures registered in a loop, and a closure
//! kept in a variable.

use di::{Builder, Cx};

use crate::borrowing::{Draw, DrawArgs, Edit, EditArgs, Paint, Panel};

pub struct Ruler {
    pub edits: u32,
}

impl Ruler {
    // ANNOTATION: a function spells out its whole signature, as every function does.
    fn new(_: Cx<'_>, panel: &mut Panel) -> Ruler {
        panel.lines.push("ruler".to_string());
        Ruler { edits: 0 }
    }

    fn painted(_: Cx<'_>, _: &Panel, ruler: &Ruler, out: &mut &mut String) {
        out.push_str(&format!(" edits={}", ruler.edits));
    }

    fn drawn(_: Cx<'_>, _: &Panel, ruler: &Ruler, draw: &mut DrawArgs<'_>) {
        let _ = write!(draw.out, " ruler:{}", ruler.edits);
    }

    fn edited(_: Cx<'_>, _: &mut Panel, ruler: &mut Ruler, _: &mut EditArgs<'_>) {
        ruler.edits += 1;
    }
}

/// A hook without a value, as a function.
fn count_lines(_: Cx<'_>, panel: &Panel, out: &mut &mut String) {
    out.push_str(&format!(" lines={}", panel.lines.len()));
}

/// Hooks chosen by data: boxed closures registered in a loop.
type PaintHook = Box<dyn Fn(Cx<'_>, &Panel, &mut &mut String)>;

fn configured(labels: &[&'static str]) -> Vec<PaintHook> {
    let mut hooks: Vec<PaintHook> = Vec::new();
    for &label in labels {
        hooks.push(Box::new(move |_, _, out| out.push_str(label)));
    }
    hooks
}

pub fn register(builder: &mut Builder, labels: &[&'static str]) {
    // The parent type comes from the function's signature: nothing is annotated at the call.
    builder.attach(Ruler::new).on::<Paint>(Ruler::painted).on::<Draw>(Ruler::drawn).on_mut::<Edit>(Ruler::edited);
    builder.on::<Paint>(count_lines);
    for hook in configured(labels) {
        builder.on::<Paint>(hook);
    }
    // ANNOTATION: a closure kept in a variable needs all of its parameter types.
    #[cfg(not(feature = "closure_in_variable"))]
    let last = |_: Cx<'_>, _: &Panel, out: &mut &mut String| out.push_str(" end");
    #[cfg(feature = "closure_in_variable")]
    let last = |_, _, out| out.push_str(" end");
    builder.on::<Paint>(last);
    // The same for a hook with a child and arguments that borrow. Without captures the closure
    // is `Copy`, so one closure serves two registrations.
    let marked = |_: Cx<'_>, _: &Panel, _: &Mark, draw: &mut DrawArgs<'_>| {
        let _ = draw.out.write_str(" mark");
    };
    builder.attach(|_, _: &mut Panel| Mark).on::<Draw>(marked).on::<Draw>(marked);
}

pub struct Mark;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::borrowing::{draw, edit, paint};

    #[test]
    fn functions_and_stored_closures_run() {
        let mut builder = Builder::new();
        register(&mut builder, &[" a", " b"]);
        let registry = builder.build();
        let cx = registry.cx();
        let mut panel = cx.create(Panel { lines: Vec::new() });
        edit(&mut panel, cx, "x");
        assert_eq!(paint(&panel, cx), " edits=1 lines=1 a b end");
        assert_eq!(draw(&panel, cx, "c"), " ruler:1 mark mark");
    }
}
