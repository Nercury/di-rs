//! `async fn` in traits is stable and works with static dispatch (`F: Factory` generics, one
//! monomorphized future type per implementation, no boxing). A *public* trait with `async fn`
//! triggers the warn-by-default `async_fn_in_trait` lint, because callers cannot later require
//! the returned future to be `Send`.
//@ type: lib
//@ stable: ok "use of `async fn` in public traits is discouraged as auto trait bounds cannot be specified"
//@ nightly: ok "use of `async fn` in public traits is discouraged as auto trait bounds cannot be specified"

pub trait Factory {
    async fn make(&self) -> u32;
}

pub struct Fixed(pub u32);

impl Factory for Fixed {
    async fn make(&self) -> u32 {
        self.0
    }
}

pub async fn make_twice<F: Factory>(factory: &F) -> u32 {
    factory.make().await + factory.make().await
}
