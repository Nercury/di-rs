//! An async constructor is `Send + Sync` like every constructor: it cannot capture an `Rc`.
//! Control: it captures an `Arc`. Rejected: an `Rc`.

use std::rc::Rc;
use std::sync::Arc;

use di::{Builder, Plugin};

pub struct Window;

pub struct TitlePlugin;

impl Plugin for TitlePlugin {
    fn register(self, builder: &mut Builder) {
        #[cfg(not(feature = "async_closure_captures_rc"))]
        let name = Arc::new(String::from("main"));
        #[cfg(feature = "async_closure_captures_rc")]
        let name = Rc::new(String::from("main"));
        builder.attach_async(async move |_, _: &mut Window| name.len());
    }
}
