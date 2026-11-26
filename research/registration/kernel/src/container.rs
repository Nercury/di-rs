//! A TypeId-keyed service container: the shared state features and bridges meet in.

use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::sync::Arc;

/// Services are stored as `Arc<T>` (usually `Arc<dyn Contract>`) under
/// `TypeId::of::<Arc<T>>()`. Providing the same type again replaces it, which is how a
/// bridge decorates an existing service.
#[derive(Default)]
pub struct Container {
    services: HashMap<TypeId, Box<dyn Any + Send + Sync>>,
}

impl Container {
    pub fn provide<T: ?Sized + Send + Sync + 'static>(&mut self, service: Arc<T>) {
        self.services.insert(TypeId::of::<Arc<T>>(), Box::new(service));
    }

    pub fn get<T: ?Sized + Send + Sync + 'static>(&self) -> Option<Arc<T>> {
        let any: &(dyn Any + Send + Sync) = &**self.services.get(&TypeId::of::<Arc<T>>())?;
        any.downcast_ref::<Arc<T>>().cloned()
    }

    pub fn has(&self, key: ServiceKey) -> bool {
        self.services.contains_key(&(key.type_id)())
    }
}

/// A service type named in a `static`, so requirement lists can live in registrations.
#[derive(Clone, Copy)]
pub struct ServiceKey {
    pub name: &'static str,
    type_id: fn() -> TypeId,
}

impl ServiceKey {
    pub const fn of<T: ?Sized + Send + Sync + 'static>(name: &'static str) -> Self {
        ServiceKey {
            name,
            type_id: TypeId::of::<Arc<T>>,
        }
    }
}
