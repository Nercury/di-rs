//! The narrowed `must_use` sentence of the crate docs: the compiler warns for a scope that is
//! created and dropped as a statement of its own or inside a `Box`, not for one created inside
//! an `Option`. The lint is denied here, so a warning is an error. Control: the two `Option`
//! forms, which compile although the scope dies on the spot. Rejected: the statement and the
//! `Box`.

use di::Cx;

pub struct Doc(pub u64);

#[deny(unused_must_use)]
pub fn dropped_on_the_spot(cx: Cx<'_>, wanted: bool) {
    wanted.then(|| cx.create(Doc(1)));
    Some(cx.create(Doc(2)));
    #[cfg(feature = "must_use_statement")]
    cx.create(Doc(3));
    #[cfg(feature = "must_use_statement")]
    Box::new(cx.create(Doc(4)));
}
