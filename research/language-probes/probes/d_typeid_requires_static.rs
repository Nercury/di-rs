//! `TypeId::of` and `dyn Any` require `'static`, so a `TypeId`-keyed registry can neither key
//! nor store borrowed (request-scoped) values such as `&'req str`. Note: a signature such as
//! `fn erase<'req>(v: &'req str) -> Box<dyn Any + 'req>` is accepted on its own, because the
//! return type's well-formedness (`'req: 'static`) becomes an implied bound inside it; every
//! caller passing non-`'static` data is rejected instead (E0521 below).
//@ type: lib
//@ stable: error[E0521] error[E0597] "requires that `'req` must outlive `'static`"
//@ nightly: error[E0521] error[E0597] "requires that `'req` must outlive `'static`"

use std::any::{Any, TypeId};

pub fn key_of_borrowed<'req>(_value: &'req str) -> TypeId {
    TypeId::of::<&'req str>()
}

/// Compiles by itself: `'req: 'static` is assumed in here and pushed onto callers.
pub fn erase<'req>(value: &'req str) -> Box<dyn Any + 'req> {
    Box::new(value)
}

pub fn caller<'req>(value: &'req str) -> usize {
    erase(value).type_id().eq(&TypeId::of::<&str>()) as usize
}

pub fn request_scope() {
    let user = String::from("ada");
    let erased: Box<dyn Any + '_> = Box::new(user.as_str());
}
