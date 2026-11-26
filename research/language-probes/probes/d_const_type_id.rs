//! `TypeId::of` is callable in const context on stable (const-stable since 1.91), so registry
//! keys can be computed into consts and statics, including through a generic `const fn`.
//@ type: lib
//@ stable: ok
//@ nightly: ok

use std::any::{Any, TypeId};

pub const U32_KEY: TypeId = TypeId::of::<u32>();

pub const fn key_of<T: ?Sized + 'static>() -> TypeId {
    TypeId::of::<T>()
}

pub static KEYS: [TypeId; 3] = [key_of::<u32>(), key_of::<String>(), key_of::<dyn Any>()];
