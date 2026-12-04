//! A scope in a `static`: a `static` is shared by every thread. Control: the registry in a
//! `static`, and a scope in a `thread_local`.

use std::cell::RefCell;
use std::sync::{Mutex, OnceLock};

use di::{Registry, Scope};

pub struct Doc(pub u64);

pub static REGISTRY: OnceLock<Registry> = OnceLock::new();

#[cfg(not(feature = "scope_in_static"))]
thread_local! {
    pub static CURRENT: RefCell<Option<Scope<Doc>>> = const { RefCell::new(None) };
}

#[cfg(feature = "scope_in_static")]
pub static CURRENT: Mutex<Option<Scope<Doc>>> = Mutex::new(None);
