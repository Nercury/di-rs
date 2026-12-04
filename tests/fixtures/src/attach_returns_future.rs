//! A closure that returns an `async` block is not an async constructor: `attach` would keep the
//! future as the child, and nothing would ever run it. Control: the constructor is an async
//! closure registered with `attach_async`. Rejected: a closure that returns an `async` block,
//! passed to `attach`.

use di::{Builder, Plugin};

pub struct Window;

pub struct Dictionary;

async fn load() -> Dictionary {
    Dictionary
}

pub struct FetchPlugin;

impl Plugin for FetchPlugin {
    fn register(self, builder: &mut Builder) {
        #[cfg(not(feature = "attach_returns_future"))]
        builder.attach_async(async |_, _: &mut Window| load().await);
        #[cfg(feature = "attach_returns_future")]
        builder.attach(|_, _: &mut Window| async { load().await });
    }
}
