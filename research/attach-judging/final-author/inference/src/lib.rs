//! judge probe: where a mod author has to write a type.
//!
//! Every module is a shape of constructor or hook, written with as few annotations as the
//! compiler accepts. What had to be written is marked `ANNOTATION` in a comment next to it;
//! `run.sh` lists those lines. The tests at the end of each module run the shape, so that a shape
//! that compiles and does the wrong thing would show.
//!
//! - `borrowing`: arguments that borrow (a bare reference, a struct of two borrows and a trait
//!   object, arguments that collect).
//! - `nested`: hooks whose child is a nested scope, emitting on it and reaching into it.
//! - `bare`: hooks without a value of their own.
//! - `functions`: functions and stored closures instead of closures written in the call.
//! - `generic`: mods that are generic over the parent type or over the event.
//! - `conditional`: a mod that attaches only to some parents, so its child is an `Option`.
//! - `replace`: a hook that rebuilds its nested scope while an event is dispatched.
//! - `rejected`: the forms the compiler rejects, one feature each.
#![forbid(unsafe_code)]

pub mod bare;
pub mod borrowing;
pub mod conditional;
pub mod functions;
pub mod generic;
pub mod nested;
pub mod rejected;
pub mod replace;
