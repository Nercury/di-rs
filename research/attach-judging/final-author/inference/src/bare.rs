//! Hooks without a value of their own: `Builder::on` and `Builder::on_mut`. The event names the
//! parent type, so nothing has to be annotated. One of them creates a scope of its own through
//! the context, uses it and drops it.

use di::Builder;

use crate::borrowing::{Edit, Paint};
use crate::nested::{Gutter, Measure, Widen};

pub fn register(builder: &mut Builder) {
    builder.on::<Paint>(|_, panel, out| out.push_str(&format!(" lines={}", panel.lines.len())));
    builder.on_mut::<Edit>(|_, panel, edit| {
        if edit.inserted.is_empty() {
            panel.lines.clear();
        }
    });
    builder.on::<Paint>(|cx, panel, out| {
        // A scope that lives for this hook only: created, emitted on and dropped.
        let mut gutter = cx.create(Gutter { width: panel.lines.len() as u32 });
        gutter.emit_mut::<Widen>(cx, &mut 5);
        let mut measured = 0;
        gutter.emit::<Measure>(cx, &mut measured);
        out.push_str(&format!(" gutter={measured} depth={}", cx.depth()));
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::borrowing::{Panel, edit, paint};

    #[test]
    fn hooks_without_a_value_run() {
        let mut builder = Builder::new();
        register(&mut builder);
        crate::nested::register(&mut builder);
        let registry = builder.build();
        let cx = registry.cx();
        let mut panel = cx.create(Panel { lines: vec!["one".to_string()] });
        // Gutter: width 1 + 5 by the Widen hook of `nested`, marks 1: measured 7.
        assert_eq!(paint(&panel, cx), " lines=1 gutter=7 depth=1");
        edit(&mut panel, cx, "");
        assert_eq!(paint(&panel, cx), " lines=0 gutter=6 depth=1");
    }
}
