//! Mods that are generic: over the parent type (a mod for any parent), and over the event (a
//! counter for any exclusive event). The child of the second carries the event in its type,
//! because a parent type has one child of a type.

use std::marker::PhantomData;

use di::{Builder, EventMut};

/// Rides along with any parent.
pub struct Born(pub u32);

pub fn register_born<P: 'static>(builder: &mut Builder) {
    builder.attach(|cx, _: &mut P| Born(cx.depth())); // ANNOTATION: the parent type, here a parameter
}

/// Counts the emits of `E` on its parent.
pub struct Emits<E>(pub u32, PhantomData<E>);

pub fn register_counter<E: EventMut>(builder: &mut Builder) {
    builder
        // ANNOTATION: the parent type, and the turbofish of the child's parameter
        .attach(|_, _: &mut E::Parent| Emits::<E>(0, PhantomData))
        .on_mut::<E>(|_, _, emits, _| emits.0 += 1);
}

/// The parent type named on the call instead of on the parameter.
pub fn register_clear(builder: &mut Builder) {
    builder.attach::<crate::borrowing::Panel, _, _>(|_, panel| panel.lines.clear()); // ANNOTATION: the parent type
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::borrowing::{Edit, Panel, edit};
    use crate::nested::{Editor, Typed, typed};

    #[test]
    fn generic_mods_run() {
        let mut builder = Builder::new();
        register_born::<Panel>(&mut builder);
        register_born::<Editor>(&mut builder);
        register_counter::<Edit>(&mut builder);
        register_counter::<Typed>(&mut builder);
        register_clear(&mut builder);
        let registry = builder.build();
        let cx = registry.cx();
        let mut panel = cx.create(Panel { lines: vec!["old".to_string()] });
        let mut editor = cx.create(Editor { name: String::new() });
        edit(&mut panel, cx, "x");
        typed(&mut editor, cx, "abc");
        assert!(panel.lines.is_empty());
        assert_eq!(panel.child::<Born>().map(|born| born.0), Some(1));
        assert_eq!(panel.child::<Emits<Edit>>().map(|emits| emits.0), Some(1));
        assert_eq!(editor.child::<Emits<Typed>>().map(|emits| emits.0), Some(3));
    }
}
