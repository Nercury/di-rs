//! JUDGE: the scenario's four mods and the base crate's `open_window`, rewritten so that an app
//! with fallible constructors can use them. What had to change is marked.
#![forbid(unsafe_code)]

use std::cell::Cell;
use std::fmt::Write;
use std::rc::Rc;

use core::{Log, Theme, Window};
use di::{Builder, Cx, Scope};

// base crate: the error parameter appears in its signature and in its return type.
pub fn open_window<E: 'static>(cx: Cx<'_, E>, title: &str) -> Result<Scope<Window>, E> {
    cx.try_create(Window::new(title))
}

// mod-theme: one type parameter, the body is unchanged.
pub fn register_theme<E: 'static>(builder: &mut Builder<E>) {
    builder.attach(|_, window: &mut Window| window.theme = Theme::Dark);
}

pub struct Logger {
    resizes: Rc<Cell<u32>>,
    sink: Option<Log>,
}
impl Drop for Logger {
    fn drop(&mut self) {
        if let Some(sink) = &self.sink {
            sink.push(format!("logger: closed after {} resizes", self.resizes.get()));
        }
    }
}

// mod-logger: one type parameter, the body is unchanged.
pub fn register_logger<E: 'static>(builder: &mut Builder<E>, sink: Option<Log>) {
    builder.attach(move |_, window: &mut Window| {
        let resizes = Rc::new(Cell::new(0));
        let counted = resizes.clone();
        window.on_resize(move |_, _| counted.set(counted.get() + 1));
        let shown = resizes.clone();
        window.on_render(move |out| {
            let _ = write!(out, "resizes={}", shown.get());
        });
        Logger { resizes, sink: sink.clone() }
    });
}

pub struct StatusBar {
    pub segments: Vec<String>,
    drop_log: Option<Log>,
}
impl Drop for StatusBar {
    fn drop(&mut self) {
        if let Some(log) = &self.drop_log {
            log.push("statusbar dropped");
        }
    }
}
pub type Attached = Rc<Scope<StatusBar>>;

// mod-statusbar: it creates a parent through the registry, and some other crate's mod of that
// parent may fail. So its own constructor becomes fallible: `try_attach`, `try_create(..)?`, `Ok`.
pub fn register_statusbar<E: 'static>(builder: &mut Builder<E>, drop_log: Option<Log>) {
    builder.try_attach(move |cx, window: &mut Window| -> Result<Attached, E> {
        let bar = Rc::new(cx.try_create(StatusBar { segments: Vec::new(), drop_log: drop_log.clone() })?);
        let shown = Rc::downgrade(&bar);
        window.on_render(move |out| {
            if let Some(bar) = shown.upgrade() {
                out.push_str("status[");
                out.push_str(&bar.segments.join(","));
                out.push(']');
            }
        });
        Ok(bar)
    });
}

pub struct Clock {
    drop_log: Option<Log>,
}
impl Drop for Clock {
    fn drop(&mut self) {
        if let Some(log) = &self.drop_log {
            log.push("clock dropped");
        }
    }
}

#[derive(Debug, PartialEq)]
pub struct NoTimeSource;

// mod-clock, now fallible: the app's error type has to convert from this crate's error.
pub fn register_clock<E: From<NoTimeSource> + 'static>(builder: &mut Builder<E>, drop_log: Option<Log>, time_source: bool) {
    builder.try_attach(move |_, bar: &mut StatusBar| {
        if !time_source {
            return Err(NoTimeSource);
        }
        bar.segments.push("clock".to_string());
        Ok(Clock { drop_log: drop_log.clone() })
    });
}
