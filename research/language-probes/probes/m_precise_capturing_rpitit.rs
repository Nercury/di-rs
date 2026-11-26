//! Precise capturing in traits (`+ use<..>` on RPITIT, stable since 1.87): a constructor trait
//! can promise that the returned future does not borrow `&self`, so callers can detach it as
//! `'static` (e.g. spawn it). Without `use<..>`, edition 2024 RPITIT captures the `&self`
//! lifetime (m_rpitit_captures_self).
//@ type: lib
//@ stable: ok
//@ nightly: ok

use std::future::Future;

pub trait Factory: Send + Sync + 'static {
    fn make(&self) -> impl Future<Output = u32> + Send + use<Self>;
}

pub struct Fixed(pub u32);

impl Factory for Fixed {
    fn make(&self) -> impl Future<Output = u32> + Send + use<> {
        let value = self.0;
        async move { value }
    }
}

fn require_static<T: 'static>(value: T) -> T {
    value
}

pub fn detach<F: Factory>(factory: &F) -> impl Future<Output = u32> + Send + 'static + use<F> {
    require_static(factory.make())
}
