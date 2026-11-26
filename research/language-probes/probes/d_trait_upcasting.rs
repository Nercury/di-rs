//! Trait upcasting (stable since 1.86): with `trait Component: Any + Send + Sync`, a
//! `&dyn Component` coerces to `&dyn Any`, and `Box`/`Arc<dyn Component>` coerce to
//! `Box`/`Arc<dyn Any + Send + Sync>`, so a registry of component trait objects can downcast to
//! concrete types without an `as_any()` method on every implementation.
//@ type: bin
//@ run
//@ stable: ok
//@ nightly: ok

use std::any::Any;
use std::sync::Arc;

trait Component: Any + Send + Sync {
    fn name(&self) -> &'static str;
}

struct Database {
    url: &'static str,
}

impl Component for Database {
    fn name(&self) -> &'static str {
        "database"
    }
}

fn main() {
    let component: &dyn Component = &Database { url: "by-ref" };
    let any: &dyn Any = component;
    let by_ref = any.downcast_ref::<Database>().map(|db| db.url);

    let boxed: Box<dyn Component> = Box::new(Database { url: "boxed" });
    let boxed_any: Box<dyn Any + Send + Sync> = boxed;
    let by_box = boxed_any.downcast::<Database>().map(|db| db.url).ok();

    let shared: Arc<dyn Component> = Arc::new(Database { url: "shared" });
    let name = shared.name();
    let shared_any: Arc<dyn Any + Send + Sync> = shared;
    let by_arc = shared_any.downcast::<Database>().map(|db| db.url).ok();

    assert_eq!((by_ref, by_box, by_arc), (Some("by-ref"), Some("boxed"), Some("shared")));
    println!("RESULT &dyn Component -> &dyn Any downcast: {by_ref:?}");
    println!("RESULT Box<dyn Component> -> Box<dyn Any + Send + Sync> downcast: {by_box:?}");
    println!("RESULT Arc<dyn Component> ({name}) -> Arc<dyn Any + Send + Sync> downcast: {by_arc:?}");
}
