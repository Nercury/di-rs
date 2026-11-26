// Check 6: a constructor that needs something besides its parent (here a database handle) can only
// get it by capturing it when the constructor is registered: `&Dependencies` holds constructors, not
// instances, so there is nothing to look up. The capture must be `'static`, so it cannot borrow.
// Rejected build: the closure borrows a local `Db`. Control (`--cfg control`): it owns an `Rc<Db>`,
// the form that lets several constructors share one handle.
#![allow(dead_code)]

#[path = "../src/original.rs"]
mod original;

pub struct Db {
    pub name: String,
}

pub struct Handler {
    pub db_name: String,
}

#[cfg(not(control))]
pub fn register(deps: &mut original::Dependencies) {
    let db = Db { name: String::from("main") };
    deps.on_one(|_, _: &u32| Handler { db_name: db.name.clone() });
}

#[cfg(control)]
pub fn register(deps: &mut original::Dependencies) {
    let db = std::rc::Rc::new(Db { name: String::from("main") });
    deps.on_one(move |_, _: &u32| Handler { db_name: db.name.clone() });
}
