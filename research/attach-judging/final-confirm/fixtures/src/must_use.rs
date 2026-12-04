//! What `#[must_use]` on `Scope` reaches. The lint is a warning; `deny` turns it into an error
//! so that a check can tell whether it fired.

use di::{Builder, Cx, Scope};

pub struct Panel {
    pub lines: u32,
}

pub struct Gutter {
    pub width: u32,
}

/// A nested parent that is created only sometimes, the form the build's own recursion tests
/// use: `condition.then(|| cx.create(..))`. Under test: the same expression with a stray `;`.
#[deny(unused_must_use)]
pub fn register_optional(builder: &mut Builder) {
    #[cfg(not(feature = "stray_semicolon_option"))]
    builder.attach(|cx, panel: &mut Panel| (panel.lines > 0).then(|| cx.create(Gutter { width: panel.lines })));
    #[cfg(feature = "stray_semicolon_option")]
    builder.attach(|cx, panel: &mut Panel| {
        (panel.lines > 0).then(|| cx.create(Gutter { width: panel.lines }));
    });
}

/// A nested parent kept in a box. Under test: with a stray `;`.
#[deny(unused_must_use)]
pub fn register_boxed(builder: &mut Builder) {
    #[cfg(not(feature = "stray_semicolon_box"))]
    builder.attach(|cx, panel: &mut Panel| Box::new(cx.create(Gutter { width: panel.lines })));
    #[cfg(feature = "stray_semicolon_box")]
    builder.attach(|cx, panel: &mut Panel| {
        Box::new(cx.create(Gutter { width: panel.lines }));
    });
}

/// A plain child of a type that is not `must_use`. Under test: with a stray `;`.
#[deny(unused_must_use)]
pub fn register_plain(builder: &mut Builder) {
    #[cfg(not(feature = "stray_semicolon_plain_child"))]
    builder.attach(|_, panel: &mut Panel| Gutter { width: panel.lines });
    #[cfg(feature = "stray_semicolon_plain_child")]
    builder.attach(|_, panel: &mut Panel| {
        Gutter { width: panel.lines };
    });
}

fn open(cx: Cx<'_>) -> Scope<Panel> {
    cx.create(Panel { lines: 1 })
}

/// The main crate: a create whose scope is not kept. Under test: as a statement.
#[deny(unused_must_use)]
pub fn discard(cx: Cx<'_>) -> u32 {
    #[cfg(not(feature = "discarded_create"))]
    let lines = open(cx).lines;
    #[cfg(feature = "discarded_create")]
    let lines = {
        open(cx);
        cx.create(Panel { lines: 2 });
        0
    };
    lines
}
