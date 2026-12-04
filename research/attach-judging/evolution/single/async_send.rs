// Async constructors that must be Send (a registry shared across threads, a create that is
// spawned): what can be erased on stable 1.100? Applies to every closure-registered design.
// rustc --cfg closure : an async closure bound by AsyncFn, erased into a Send boxed future.
// rustc --cfg boxed   : a closure that returns the boxed Send future itself.
// rustc --cfg by_trait: a mod written as a trait impl with `-> impl Future + Send`.
#![allow(dead_code, unexpected_cfgs)]
use std::future::Future;
use std::pin::Pin;

type Erased<'a> = Pin<Box<dyn Future<Output = u32> + Send + 'a>>;

trait AsyncRun<P>: Send + Sync {
    fn run<'a>(&'a self, parent: &'a mut P) -> Erased<'a>;
}

fn assert_shareable<P>(_: &dyn AsyncRun<P>) {}

#[cfg(closure)]
mod closure {
    use super::*;
    pub struct Ctor<F>(pub F);
    impl<P: Send, F> AsyncRun<P> for Ctor<F>
    where
        F: for<'a> AsyncFn(&'a mut P) -> u32 + Send + Sync,
    {
        fn run<'a>(&'a self, parent: &'a mut P) -> Erased<'a> {
            Box::pin(async move { (self.0)(parent).await })
        }
    }
    pub fn demo() {
        let ctor = Ctor(async |parent: &mut String| {
            parent.push('!');
            parent.len() as u32
        });
        assert_shareable::<String>(&ctor);
    }
}

#[cfg(boxed)]
mod boxed {
    use super::*;
    pub struct Ctor<F>(pub F);
    impl<P: Send, F> AsyncRun<P> for Ctor<F>
    where
        F: for<'a> Fn(&'a mut P) -> Erased<'a> + Send + Sync,
    {
        fn run<'a>(&'a self, parent: &'a mut P) -> Erased<'a> {
            (self.0)(parent)
        }
    }
    pub fn demo() {
        // The mod author boxes: one allocation, and the ceremony is theirs.
        fn ctor<P, F: for<'a> Fn(&'a mut P) -> Erased<'a> + Send + Sync>(f: F) -> Ctor<F> {
            Ctor(f)
        }
        let ctor = ctor(|parent: &mut String| {
            Box::pin(async move {
                parent.push('!');
                parent.len() as u32
            })
        });
        assert_shareable::<String>(&ctor);
    }
}

#[cfg(by_trait)]
mod by_trait {
    use super::*;
    pub trait AsyncMod<P>: Send + Sync {
        fn attach(&self, parent: &mut P) -> impl Future<Output = u32> + Send;
    }
    pub struct Ctor<M>(pub M);
    impl<P: Send, M: AsyncMod<P>> AsyncRun<P> for Ctor<M> {
        fn run<'a>(&'a self, parent: &'a mut P) -> Erased<'a> {
            Box::pin(self.0.attach(parent))
        }
    }
    pub struct Exclaim;
    impl AsyncMod<String> for Exclaim {
        async fn attach(&self, parent: &mut String) -> u32 {
            parent.push('!');
            parent.len() as u32
        }
    }
    pub fn demo() {
        assert_shareable::<String>(&Ctor(Exclaim));
    }
}

fn main() {
    #[cfg(closure)]
    closure::demo();
    #[cfg(boxed)]
    boxed::demo();
    #[cfg(by_trait)]
    by_trait::demo();
}
