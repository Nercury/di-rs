//! A panic in a constructor or in a hook leaves the registry and the scope usable, but the
//! compiler cannot know that: a registry keeps closures and a scope keeps children of any type,
//! so neither a `Cx` nor a `Scope` is `UnwindSafe`. Code that catches such a panic and goes on
//! says so with `AssertUnwindSafe`. Control: a create and a use of the scope under
//! `catch_unwind`, each inside `AssertUnwindSafe`. Rejected: the same two without it.

use std::panic::{AssertUnwindSafe, catch_unwind};

use di::{Cx, Scope};

pub struct Document {
    pub text: String,
}

#[cfg(not(feature = "unwind_needs_assert"))]
pub fn open(cx: Cx<'_>, text: String) -> Option<usize> {
    let document = catch_unwind(AssertUnwindSafe(|| cx.create(Document { text }))).ok()?;
    catch_unwind(AssertUnwindSafe(|| Scope::child_count(&document))).ok()
}

#[cfg(feature = "unwind_needs_assert")]
pub fn open(cx: Cx<'_>, text: String) -> Option<usize> {
    let document = catch_unwind(|| cx.create(Document { text })).ok()?;
    catch_unwind(|| Scope::child_count(&document)).ok()
}
