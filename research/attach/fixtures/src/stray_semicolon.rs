//! A constructor that ends in a stray `;` returns `()`, which is a pure patch: what it built dies
//! inside it and nothing rides along. `Scope` is `must_use`, so for a nested parent the compiler
//! reports it. Control: the constructor returns the scope it created. Rejected: the same
//! expression with a `;` after it. The lint is a warning; `deny` turns it into the error that the
//! check quotes.

use di::Builder;

pub struct Panel {
    pub lines: u32,
}

pub struct Gutter {
    pub width: u32,
}

#[deny(unused_must_use)]
pub fn register(builder: &mut Builder) {
    #[cfg(not(feature = "stray_semicolon"))]
    builder.attach(|cx, panel: &mut Panel| cx.create(Gutter { width: panel.lines }));
    #[cfg(feature = "stray_semicolon")]
    builder.attach(|cx, panel: &mut Panel| {
        cx.create(Gutter { width: panel.lines });
    });
}
