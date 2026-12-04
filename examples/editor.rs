//! An editor put together from mods, in one file. Every module stands for a crate:
//!
//! - `editor_core` is the base crate. It defines `Window`, the two events of a window and the
//!   window's behaviour. It knows no mod and depends on `di` alone.
//! - `mod_theme`, `mod_logger` and `mod_statusbar` are mods of `Window`: a patch, a child with
//!   state, and a child that is a parent itself. `mod_clock` is a mod of the status bar that
//!   `mod_statusbar` attaches to windows; `mod_statusbar` does not know it.
//! - Every mod crate exports its registration as a plugin type: `ThemePlugin`, `LoggerPlugin`,
//!   `StatusBarPlugin` and `ClockPlugin`.
//! - `app` is the main crate, the only one that names every mod. It adds their plugins, locks
//!   the registry, opens a window, renders it, resizes it twice, renders it again and drops it.
//!
//! `cargo run --example editor` prints the two renderings and then what was dropped, in order:
//!
//! ```text
//! main 800x600 dark resizes=0 status[clock]
//! main 640x480 dark resizes=2 status[clock]
//! clock dropped
//! statusbar dropped
//! logger: closed after 2 resizes
//! window dropped
//! ```

#![forbid(unsafe_code)]

/// The base crate: `Window` is plain data. It implements no trait of `di` and holds nothing of
/// its mods. What this crate writes for `di` is on the scope side: two events, and the
/// behaviour that emits them.
pub mod editor_core {
    use std::fmt::Write;
    use std::sync::{Arc, Mutex, PoisonError};

    use di::{Cx, Event, EventMut, Scope};

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Theme {
        Light,
        Dark,
    }

    pub struct Window {
        pub title: String,
        pub size: (u32, u32),
        pub theme: Theme,
        /// Scaffolding of this example, see [`Window::record_drop`].
        dropped: Option<Log>,
    }

    impl Window {
        pub const DEFAULT_SIZE: (u32, u32) = (800, 600);

        /// A light window at the default size.
        pub fn new(title: impl Into<String>) -> Window {
            Window {
                title: title.into(),
                size: Window::DEFAULT_SIZE,
                theme: Theme::Light,
                dropped: None,
            }
        }

        /// Scaffolding: makes the window write `window dropped` to `log` when it is dropped.
        pub fn record_drop(&mut self, log: Log) {
            self.dropped = Some(log);
        }
    }

    impl Drop for Window {
        fn drop(&mut self) {
            if let Some(log) = &self.dropped {
                log.push("window dropped");
            }
        }
    }

    /// Emitted after the size of a window changed. An exclusive event: its hooks may change the
    /// window and their own child, and resizing needs `&mut Scope<Window>`.
    pub enum Resized {}

    impl EventMut for Resized {
        type Parent = Window;
        type Args<'a> = ResizedArgs;
    }

    /// `non_exhaustive`: other crates read the field, but only this crate can construct the
    /// value, so every emit of [`Resized`] starts in [`WindowOps::resize`]. Between the modules
    /// of one file, as here, the attribute keeps nobody out.
    #[non_exhaustive]
    pub struct ResizedArgs {
        /// The size before; the window has the new one.
        pub from: (u32, u32),
    }

    /// Emitted while a window renders, after the window wrote its own part. A shared event: its
    /// hooks only read the window and their child, and rendering works through `&Scope<Window>`.
    pub enum Render {}

    impl Event for Render {
        type Parent = Window;
        type Args<'a> = RenderArgs<'a>;
    }

    #[non_exhaustive]
    pub struct RenderArgs<'a> {
        /// The rendering so far, lent by whoever renders. Hooks append to it.
        pub out: &'a mut String,
    }

    /// Creates a window together with whatever the registered mods attach to windows.
    pub fn open_window(cx: Cx<'_>, title: &str) -> Scope<Window> {
        cx.create(Window::new(title))
    }

    /// The behaviour of a window that mods take part in. It is on the scope, because that is
    /// where the mods' state lives: a bare `Window` has no `resize` and no `render`.
    pub trait WindowOps {
        fn resize(&mut self, cx: Cx<'_>, width: u32, height: u32);

        /// `<title> <width>x<height> <theme>` and whatever the mods add.
        fn render(&self, cx: Cx<'_>) -> String;
    }

    impl WindowOps for Scope<Window> {
        fn resize(&mut self, cx: Cx<'_>, width: u32, height: u32) {
            let mut resized = ResizedArgs { from: self.size };
            self.size = (width, height);
            cx.emit_mut::<Resized>(self, &mut resized);
        }

        fn render(&self, cx: Cx<'_>) -> String {
            let theme = match self.theme {
                Theme::Light => "light",
                Theme::Dark => "dark",
            };
            let mut out = String::new();
            let (width, height) = self.size;
            let _ = write!(out, "{} {width}x{height} {theme}", self.title);
            cx.emit::<Render>(self, &mut RenderArgs { out: &mut out });
            out
        }
    }

    /// Scaffolding shared by the crates of this example: a list of lines that values append to
    /// and the app reads. It is the logger's sink and the recorder of drops.
    ///
    /// The mods' registrations capture it, and what a registered closure captures has to be
    /// `Send + Sync`: the list is shared through an `Arc`, behind a lock.
    ///
    /// Every plugin takes it as an `Option` field. This example always passes one, to show what
    /// is dropped and when; with `None` the same mods run and nothing is written.
    #[derive(Clone, Default)]
    pub struct Log(Arc<Mutex<Vec<String>>>);

    impl Log {
        pub fn push(&self, line: impl Into<String>) {
            self.lines().push(line.into());
        }

        /// Removes and returns the lines written so far.
        pub fn take(&self) -> Vec<String> {
            std::mem::take(&mut *self.lines())
        }

        fn lines(&self) -> std::sync::MutexGuard<'_, Vec<String>> {
            self.0.lock().unwrap_or_else(PoisonError::into_inner)
        }
    }
}

/// A mod of `Window` that only patches: every window becomes dark. It keeps nothing.
pub mod mod_theme {
    use super::editor_core::{Theme, Window};

    /// A plugin without fields: adding it twice registers it once.
    pub struct ThemePlugin;

    impl di::Plugin for ThemePlugin {
        fn register(self, builder: &mut di::Builder) {
            builder.attach(|_, window: &mut Window| window.theme = Theme::Dark);
        }
    }
}

/// A mod of `Window` with state: counts the resizes, shows the count in every rendering and
/// reports it when the window dies.
///
/// The count is a plain field of [`Logger`](mod_logger::Logger), the child this mod attaches.
/// The window's scope owns the logger and lends it to the two hooks.
pub mod mod_logger {
    use std::fmt::Write;

    use super::editor_core::{Log, Render, Resized, Window};

    // `must_use`: a logger that is built and not returned from the constructor, as a stray `;`
    // at the end of the constructor does it, would die there without a word from the compiler.
    #[must_use = "a logger counts only while it rides along with a window"]
    pub struct Logger {
        pub resizes: u32,
        sink: Option<Log>,
    }

    impl Drop for Logger {
        fn drop(&mut self) {
            if let Some(sink) = &self.sink {
                sink.push(format!("logger: closed after {} resizes", self.resizes));
            }
        }
    }

    /// Attaches a [`Logger`] to every window.
    pub struct LoggerPlugin {
        /// Receives the closing line of each logger; without one the loggers close silently.
        pub sink: Option<Log>,
    }

    impl di::Plugin for LoggerPlugin {
        fn register(self, builder: &mut di::Builder) {
            let LoggerPlugin { sink } = self;
            builder
                .attach(move |_, _: &mut Window| Logger {
                    resizes: 0,
                    sink: sink.clone(),
                })
                .on_mut::<Resized>(|_, window, logger, resized| {
                    if window.size != resized.from {
                        logger.resizes += 1;
                    }
                })
                .on::<Render>(|_, _, logger, render| {
                    let _ = write!(render.out, " resizes={}", logger.resizes);
                });
        }
    }
}

/// Defines `StatusBar` and attaches one to every `Window`. The status bar is created through
/// the registry, so it is a parent itself and gets its own mods.
pub mod mod_statusbar {
    use di::Scope;

    use super::editor_core::{Log, Render, Window};

    pub struct StatusBar {
        pub segments: Vec<String>,
        /// Scaffolding: receives `statusbar dropped`.
        dropped: Option<Log>,
    }

    impl StatusBar {
        /// Appends `status[seg1,seg2]`.
        pub fn render_into(&self, out: &mut String) {
            out.push_str("status[");
            out.push_str(&self.segments.join(","));
            out.push(']');
        }
    }

    impl Drop for StatusBar {
        fn drop(&mut self) {
            if let Some(log) = &self.dropped {
                log.push("statusbar dropped");
            }
        }
    }

    /// The status bar of `window` with its own children, if this mod is registered.
    ///
    /// The status bar has two names. Its mods register for `StatusBar`, the type that is
    /// created. In the window's scope it is a `Scope<StatusBar>`, and
    /// `Scope::child::<StatusBar>(window)` finds nothing. This accessor spells the second name
    /// so that callers need not.
    pub fn of(window: &Scope<Window>) -> Option<&Scope<StatusBar>> {
        Scope::child(window)
    }

    /// Attaches a status bar to every window and shows it in the window's rendering.
    pub struct StatusBarPlugin {
        /// Scaffolding: receives `statusbar dropped`.
        pub dropped: Option<Log>,
    }

    impl di::Plugin for StatusBarPlugin {
        fn register(self, builder: &mut di::Builder) {
            let StatusBarPlugin { dropped } = self;
            builder
                .attach(move |cx, _: &mut Window| {
                    cx.create(StatusBar {
                        segments: Vec::new(),
                        dropped: dropped.clone(),
                    })
                })
                .on::<Render>(|_, _, bar, render| {
                    render.out.push(' ');
                    bar.render_into(render.out);
                });
        }
    }
}

/// A mod of `StatusBar`, which `mod_statusbar` attaches to windows: adds the `clock` segment and
/// attaches a [`Clock`](mod_clock::Clock) to the status bar. A mod of a mod.
pub mod mod_clock {
    use super::editor_core::Log;
    use super::mod_statusbar::{StatusBar, StatusBarPlugin};

    #[must_use = "a clock runs only while it rides along with a status bar"]
    pub struct Clock {
        /// Scaffolding: receives `clock dropped`.
        dropped: Option<Log>,
    }

    impl Drop for Clock {
        fn drop(&mut self) {
            if let Some(log) = &self.dropped {
                log.push("clock dropped");
            }
        }
    }

    /// Adds the `clock` segment to every status bar and attaches a [`Clock`] to it.
    pub struct ClockPlugin {
        /// Scaffolding: receives `clock dropped`.
        pub dropped: Option<Log>,
    }

    impl di::Plugin for ClockPlugin {
        fn register(self, builder: &mut di::Builder) {
            let ClockPlugin { dropped } = self;
            // Without the status bar's plugin no status bar is created, and this mod would never
            // run. That plugin has fields, configuration, so adding it is left to the app;
            // `Builder::build` reports it if the app did not.
            builder.require::<StatusBarPlugin>();
            builder.attach(move |_, bar: &mut StatusBar| {
                bar.segments.push("clock".to_string());
                Clock {
                    dropped: dropped.clone(),
                }
            });
        }
    }
}

/// The main crate: the only one that names every mod.
pub mod app {
    use di::{Builder, Scope};

    use super::editor_core::{Log, WindowOps, open_window};
    use super::mod_clock::{Clock, ClockPlugin};
    use super::mod_logger::{Logger, LoggerPlugin};
    use super::mod_statusbar::{self, StatusBarPlugin};
    use super::mod_theme::ThemePlugin;

    /// Adds the plugin of every mod, in the order in which their patches and hooks are to run.
    /// `log` is the logger's sink and the recorder of drops.
    pub fn register_all(builder: &mut Builder, log: &Log) {
        builder.add(ThemePlugin);
        builder.add(LoggerPlugin {
            sink: Some(log.clone()),
        });
        builder.add(StatusBarPlugin {
            dropped: Some(log.clone()),
        });
        builder.add(ClockPlugin {
            dropped: Some(log.clone()),
        });
    }

    /// What a run shows.
    pub struct Run {
        pub first_render: String,
        pub second_render: String,
        /// What the window and the children of its mods wrote while they were dropped.
        pub dropped: Vec<String>,
    }

    pub fn run() -> Run {
        let log = Log::default();
        let mut builder = Builder::new();
        register_all(&mut builder, &log);
        // Locked: a registry has no method that registers.
        let registry = builder.build();
        let cx = registry.cx();

        let mut window = open_window(cx, "main");
        window.record_drop(log.clone());
        let first_render = window.render(cx);
        window.resize(cx, 1024, 768);
        window.resize(cx, 640, 480);
        let second_render = window.render(cx);

        // What the mods built rides along in the window's scope and is found by its type.
        let logger = Scope::child::<Logger>(&window).expect("mod_logger is registered");
        assert_eq!(logger.resizes, 2);
        // The status bar is a parent of its own: its scope, not the window's, holds the clock.
        let bar = mod_statusbar::of(&window).expect("mod_statusbar is registered");
        assert!(Scope::child::<Clock>(bar).is_some());
        assert!(Scope::child::<Clock>(&window).is_none());

        // The children die with the window, newest first, and the window after them.
        drop(window);
        Run {
            first_render,
            second_render,
            dropped: log.take(),
        }
    }
}

fn main() {
    let run = app::run();
    println!("{}", run.first_render);
    println!("{}", run.second_render);
    for line in run.dropped {
        println!("{line}");
    }
}
