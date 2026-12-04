//! Each function holds one fixture. Without its feature it is the control, which compiles; with
//! the feature the one difference that the compiler must reject.

#![forbid(unsafe_code)]
#![allow(dead_code)]

use std::fmt;

pub struct Window;
pub struct Bar;

#[derive(Debug)]
pub struct Offline;

impl fmt::Display for Offline {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("offline")
    }
}

impl std::error::Error for Offline {}

/// The error of a fallible constructor is a `std::error::Error`; a `String` is not one.
pub fn try_attach_string_error(builder: &mut di_h1::Builder) {
    #[cfg(not(feature = "try_attach_string_error"))]
    builder.try_attach(|_, _: &mut Window| Err::<u8, Offline>(Offline));
    #[cfg(feature = "try_attach_string_error")]
    builder.try_attach(|_, _: &mut Window| Err::<u8, String>("offline".to_string()));
}

/// `?` on a nested create needs a constructor that returns a `Result`: `try_attach`.
#[allow(clippy::needless_question_mark)]
pub fn question_mark_in_attach(builder: &mut di_h1::Builder) {
    #[cfg(not(feature = "question_mark_in_attach"))]
    builder.try_attach(|cx, _: &mut Window| Ok::<_, di_h1::Error>(cx.try_create(Bar)?));
    #[cfg(feature = "question_mark_in_attach")]
    builder.attach(|cx, _: &mut Window| cx.try_create(Bar)?);
}

fn local<T>(_: T) {}
fn send<T: Send>(_: T) {}

/// The future of `create_async` holds the scope it builds, and a scope is not `Send`.
pub fn create_async_send(cx: di_h1::Cx<'_>) {
    #[cfg(not(feature = "create_async_send"))]
    local(cx.create_async(Window));
    #[cfg(feature = "create_async_send")]
    send(cx.create_async(Window));
}

/// An async constructor is `Send + Sync` like every constructor: it cannot capture an `Rc`.
pub fn async_closure_rc_capture(builder: &mut di_h1::Builder) {
    #[cfg(not(feature = "async_closure_rc_capture"))]
    let name = std::sync::Arc::new(String::from("main"));
    #[cfg(feature = "async_closure_rc_capture")]
    let name = std::rc::Rc::new(String::from("main"));
    builder.attach_async(async move |_, _: &mut Window| name.len());
}

/// An async closure that takes the parent by reference is not a constructor for `attach`.
pub fn async_closure_to_attach(builder: &mut di_h1::Builder) {
    #[cfg(not(feature = "async_closure_to_attach"))]
    builder.attach_async(async |_, window: &mut Window| {
        let _ = window;
        1u8
    });
    #[cfg(feature = "async_closure_to_attach")]
    builder.attach(async |_, window: &mut Window| {
        let _ = window;
        1u8
    });
}

fn register_with_sink(builder: &mut di_b::Builder, sink: Option<String>) {
    let _ = (builder, sink);
}

/// `include` takes a registration without arguments; one with an argument goes through
/// `include_with`.
pub fn include_registration_with_argument(builder: &mut di_b::Builder) {
    #[cfg(not(feature = "include_registration_with_argument"))]
    builder.include_with(register_with_sink, None);
    #[cfg(feature = "include_registration_with_argument")]
    builder.include(register_with_sink);
}

pub struct IsPlugin;

impl di_c::Plugin for IsPlugin {
    fn register(self, _: &mut di_c::Builder) {}
}

pub struct NotPlugin;

/// `add` takes a plugin.
pub fn add_non_plugin(builder: &mut di_c::Builder) {
    #[cfg(not(feature = "add_non_plugin"))]
    builder.add(IsPlugin);
    #[cfg(feature = "add_non_plugin")]
    builder.add(NotPlugin);
}

/// As `add_non_plugin`, with the plugin impl for registration functions left out of di: what
/// that impl does to the message.
pub fn add_non_plugin_without_fn_plugins(builder: &mut di_c::Builder) {
    #[cfg(not(feature = "add_non_plugin_without_fn_plugins"))]
    builder.add(IsPlugin);
    #[cfg(feature = "add_non_plugin_without_fn_plugins")]
    builder.add(NotPlugin);
}

/// `require` names a plugin type.
pub fn require_non_plugin(builder: &mut di_c::Builder) {
    #[cfg(not(feature = "require_non_plugin"))]
    builder.require::<IsPlugin>();
    #[cfg(feature = "require_non_plugin")]
    builder.require::<NotPlugin>();
}

pub struct ByReference;

/// `register` takes the plugin by value, so that its fields move into the closures.
#[cfg(not(feature = "plugin_register_by_reference"))]
impl di_c::Plugin for ByReference {
    fn register(self, _: &mut di_c::Builder) {}
}

#[cfg(feature = "plugin_register_by_reference")]
impl di_c::Plugin for ByReference {
    fn register(&self, _: &mut di_c::Builder) {}
}

/// Erasing an async constructor into a `Send` boxed future, which a scope that can move between
/// threads would need. A trait whose method returns `impl Future + Send` can be erased that way;
/// an `AsyncFn` closure cannot, since its future cannot be bounded on stable.
pub trait SendMod: Send + Sync + 'static {
    fn construct(&self, parent: &mut u8) -> impl Future<Output = u8> + Send;
}

type SendFuture<'a> = std::pin::Pin<Box<dyn Future<Output = u8> + Send + 'a>>;

#[cfg(not(feature = "async_closure_send_erasure"))]
pub fn erase<'a, M: SendMod>(constructor: &'a M, parent: &'a mut u8) -> SendFuture<'a> {
    Box::pin(constructor.construct(parent))
}

#[cfg(feature = "async_closure_send_erasure")]
pub fn erase<'a, F>(constructor: &'a F, parent: &'a mut u8) -> SendFuture<'a>
where
    F: AsyncFn(&mut u8) -> u8 + Send + Sync + 'static,
{
    Box::pin(constructor(parent))
}
