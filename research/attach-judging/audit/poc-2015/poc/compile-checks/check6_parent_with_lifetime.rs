// Check 6: parents are keyed by `TypeId`, which needs `P: 'static`, so a type that borrows (a request
// that points into a buffer) cannot be a parent. Rejected build: `Request<'a>` borrowing a local
// `String`. Control (`--cfg control`): a `Request<'static>` pointing at a string literal.
#![allow(dead_code)]

#[path = "../src/original.rs"]
mod original;

pub struct Request<'a> {
    pub path: &'a str,
}

#[cfg(not(control))]
pub fn handle(deps: &original::Dependencies, raw: String) {
    let request = Request { path: &raw };
    let _scope = deps.create_dependencies(request);
}

#[cfg(control)]
pub fn handle(deps: &original::Dependencies, _raw: String) {
    let request = Request { path: "/static" };
    let _scope = deps.create_dependencies(request);
}
