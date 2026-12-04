//! A constructor that ends in a stray `;` returns `()`, which is a pure patch: what it built dies
//! inside it and nothing rides along. `Scope` is `must_use`, so the compiler reports a nested
//! parent that is created and dropped where it stands, as a statement of its own or inside a
//! `Box`. Control: the first two constructors return what they created. Rejected: the same
//! expressions with a `;` after them. The lint is a warning; `deny` turns it into the error
//! that the test looks for.
//!
//! The lint does not look into an `Option`. The third constructor drops the scope that `then`
//! returned, in both forms, and the control compiles all the same.

use di::{Builder, Plugin};

pub struct Panel {
    pub lines: u32,
}

pub struct Gutter {
    pub width: u32,
}

pub struct Ruler {
    pub width: u32,
}

pub struct Margin {
    pub width: u32,
}

/// The mod crate of this fixture, registered as a plugin.
pub struct ModPlugin;

#[deny(unused_must_use)]
impl Plugin for ModPlugin {
    fn register(self, builder: &mut Builder) {
        #[cfg(not(feature = "stray_semicolon"))]
        builder.attach(|cx, panel: &mut Panel| cx.create(Gutter { width: panel.lines }));
        #[cfg(feature = "stray_semicolon")]
        builder.attach(|cx, panel: &mut Panel| {
            cx.create(Gutter { width: panel.lines });
        });

        #[cfg(not(feature = "stray_semicolon"))]
        builder.attach(|cx, panel: &mut Panel| Box::new(cx.create(Ruler { width: panel.lines })));
        #[cfg(feature = "stray_semicolon")]
        builder.attach(|cx, panel: &mut Panel| {
            Box::new(cx.create(Ruler { width: panel.lines }));
        });

        builder.attach(|cx, panel: &mut Panel| {
            (panel.lines > 0).then(|| cx.create(Margin { width: panel.lines }));
        });
    }
}
