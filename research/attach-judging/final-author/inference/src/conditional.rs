//! A mod that decides per parent whether it attaches anything: its child is an `Option`, here of
//! a nested scope. The hook gets `&mut Option<Scope<Gutter>>` without an annotation. The child is
//! stored either way: a parent the mod declines still carries a `None`.

use di::Builder;

use crate::borrowing::{Edit, Panel};
use crate::nested::{Gutter, Widen};

pub fn register(builder: &mut Builder) {
    builder
        // ANNOTATION: the parent type
        .attach(|cx, panel: &mut Panel| (panel.lines.len() > 1).then(|| cx.create(Gutter { width: 1 })))
        .on_mut::<Edit>(|cx, _, gutter, _| {
            if let Some(gutter) = gutter {
                gutter.emit_mut::<Widen>(cx, &mut 1);
            }
        });
}

#[cfg(test)]
mod tests {
    use di::Scope;

    use super::*;
    use crate::borrowing::edit;

    #[test]
    fn a_conditional_child_is_an_option() {
        let mut builder = Builder::new();
        register(&mut builder);
        crate::nested::register(&mut builder);
        let registry = builder.build();
        let cx = registry.cx();

        let mut long = cx.create(Panel { lines: vec!["a".to_string(), "b".to_string()] });
        edit(&mut long, cx, "c");
        let gutter = long.child::<Option<Scope<Gutter>>>().expect("the child is stored");
        assert_eq!(gutter.as_ref().map(|gutter| gutter.width), Some(2));

        let short = cx.create(Panel { lines: Vec::new() });
        assert!(short.child::<Option<Scope<Gutter>>>().is_some_and(|gutter| gutter.is_none()));
        assert_eq!(short.child_count(), 1);
        // The type the mod would be asked for without the `Option` is not there.
        assert!(long.child::<Scope<Gutter>>().is_none());
    }
}
