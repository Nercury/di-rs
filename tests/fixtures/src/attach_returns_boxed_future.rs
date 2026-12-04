//! A future that has a name is a future too: a boxed one, and one returned by an `async fn`.
//! Control: both constructors are registered with `attach_async`. Rejected: both are passed to
//! `attach`.

use std::future::Future;
use std::pin::Pin;

use di::{Builder, Plugin};

pub struct Window;

pub struct Dictionary;

async fn load() -> Dictionary {
    Dictionary
}

type Counting = Pin<Box<dyn Future<Output = u8> + Send>>;

fn count() -> Counting {
    Box::pin(async { 1 })
}

pub struct FetchPlugin;

impl Plugin for FetchPlugin {
    fn register(self, builder: &mut Builder) {
        #[cfg(not(feature = "attach_returns_boxed_future"))]
        builder.attach_async(async |_, _: &mut Window| count().await);
        #[cfg(not(feature = "attach_returns_boxed_future"))]
        builder.attach_async(async |_, _: &mut Window| load().await);
        #[cfg(feature = "attach_returns_boxed_future")]
        builder.attach(|_, _: &mut Window| count());
        #[cfg(feature = "attach_returns_boxed_future")]
        builder.attach(|_, _: &mut Window| load());
    }
}
