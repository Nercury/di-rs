//! `?` on a create that may fail needs a constructor that returns a `Result`, which is what
//! `try_attach` takes. Control: `try_attach` with `?` on a nested `try_create`. Rejected: the
//! same `?` in a constructor passed to `attach`.

use di::{Builder, Plugin};

pub struct Window;

pub struct Bar;

pub struct BarPlugin;

impl Plugin for BarPlugin {
    fn register(self, builder: &mut Builder) {
        #[cfg(not(feature = "question_mark_in_attach"))]
        builder.try_attach(|cx, _: &mut Window| Ok::<_, di::Error>(cx.try_create(Bar)?));
        #[cfg(feature = "question_mark_in_attach")]
        builder.attach(|cx, _: &mut Window| cx.try_create(Bar)?);
    }
}
