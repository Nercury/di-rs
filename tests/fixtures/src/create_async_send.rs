//! The future of `create_async` holds the scope it builds, and a scope is not `Send`: an async
//! create cannot be spawned on another thread. Control: the future is passed on where nothing
//! asks for `Send`. Rejected: where something does.

use di::Cx;

pub struct Window;

fn local<T>(_: T) {}

fn send<T: Send>(_: T) {}

pub fn open(cx: Cx<'_>) {
    #[cfg(not(feature = "create_async_send"))]
    local(cx.create_async(Window));
    #[cfg(feature = "create_async_send")]
    send(cx.create_async(Window));
}
