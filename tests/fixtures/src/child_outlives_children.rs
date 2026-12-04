//! `Scope::parts` lends the parent and, in a `Children` handle, the children, both mutable at
//! once. What the handle finds borrows from the handle, not from the scope: it is used where
//! `parts` was called, and cannot be returned from that function together with the parent.
//! Control: a function changes the parent and a child next to each other and returns what it
//! counted. Rejected: it returns the two references.

use di::Scope;

pub struct Page {
    pub lines: u32,
}

/// A child of a page.
pub struct Cursor {
    pub line: u32,
}

#[cfg(not(feature = "child_outlives_children"))]
pub fn to_the_end(page: &mut Scope<Page>) -> Option<u32> {
    let (page, mut children) = Scope::parts(page);
    let cursor = children.get_mut::<Cursor>()?;
    page.lines += 1;
    cursor.line = page.lines;
    Some(cursor.line)
}

#[cfg(feature = "child_outlives_children")]
pub fn to_the_end(page: &mut Scope<Page>) -> Option<(&mut Page, &mut Cursor)> {
    let (page, mut children) = Scope::parts(page);
    let cursor = children.get_mut::<Cursor>()?;
    Some((page, cursor))
}
