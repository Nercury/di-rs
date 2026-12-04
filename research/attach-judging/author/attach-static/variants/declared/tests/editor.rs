//! The editor scenario on the `declared` variant. Each module stands for one crate of the
//! scenario; the code a role writes is the same as on `di` except where a comment says so.

use std::cell::RefCell;
use std::rc::Rc;

use di_declared as di;

type Sink = Rc<RefCell<Vec<String>>>;

/// Writes its label into the sink when dropped.
pub struct Note(pub Sink, pub &'static str);

impl Drop for Note {
    fn drop(&mut self) {
        self.0.borrow_mut().push(self.1.to_string());
    }
}

mod core {
    use std::fmt::Write;

    use super::{Note, di};
    use di::{Create, Scope};

    pub struct Window {
        pub title: String,
        pub size: (u32, u32),
        pub dark: bool,
        // Held to be dropped with the window.
        pub _note: Note,
    }

    pub trait WindowMod {
        fn resized(&mut self, _window: &mut Window) {}
        fn render(&self, _window: &Window, _out: &mut String) {}
    }

    impl WindowMod for () {}

    impl<Last: WindowMod, Earlier: WindowMod> WindowMod for (Last, Earlier) {
        fn resized(&mut self, window: &mut Window) {
            self.1.resized(window);
            self.0.resized(window);
        }

        fn render(&self, window: &Window, out: &mut String) {
            self.1.render(window, out);
            self.0.render(window, out);
        }
    }

    pub trait OpenWindow {
        fn resize(&mut self, width: u32, height: u32);
        fn render(&self) -> String;
    }

    impl<K: WindowMod> OpenWindow for Scope<Window, K> {
        fn resize(&mut self, width: u32, height: u32) {
            let (window, children) = self.parts_mut();
            window.size = (width, height);
            children.resized(window);
        }

        fn render(&self) -> String {
            let (window, children) = self.parts();
            let theme = if window.dark { "dark" } else { "light" };
            let mut out = String::new();
            let _ = write!(out, "{} {}x{} {theme}", window.title, window.size.0, window.size.1);
            children.render(window, &mut out);
            out
        }
    }

    // Differs from `di`: no index parameter, and no registration function, since the app declares
    // `Window` as a parent type.
    pub fn open_window<C>(cx: &C, title: &str, note: Note) -> Scope<Window, C::Children>
    where
        C: Create<Window>,
        C::Children: WindowMod,
    {
        cx.create(Window { title: title.to_string(), size: (800, 600), dark: false, _note: note })
    }
}

mod mod_theme {
    use super::core::Window;
    use super::di::{self, Attach, Mod};

    pub struct DarkTheme;

    impl<C> Mod<Window, C> for DarkTheme {
        type Child = ();

        fn attach(&self, window: &mut Window, _cx: &C) {
            window.dark = true;
        }
    }

    pub fn register() -> Attach<Window, DarkTheme> {
        di::attach(DarkTheme)
    }
}

mod mod_logger {
    use std::fmt::Write;

    use super::Sink;
    use super::core::{Window, WindowMod};
    use super::di::{self, Attach, Mod};

    pub struct Logger(pub Sink);

    pub struct ResizeLog {
        resizes: u32,
        sink: Sink,
    }

    impl<C> Mod<Window, C> for Logger {
        type Child = ResizeLog;

        fn attach(&self, _window: &mut Window, _cx: &C) -> ResizeLog {
            ResizeLog { resizes: 0, sink: self.0.clone() }
        }
    }

    impl WindowMod for ResizeLog {
        fn resized(&mut self, _window: &mut Window) {
            self.resizes += 1;
        }

        fn render(&self, _window: &Window, out: &mut String) {
            let _ = write!(out, " resizes={}", self.resizes);
        }
    }

    impl Drop for ResizeLog {
        fn drop(&mut self) {
            self.sink.borrow_mut().push(format!("logger: closed after {} resizes", self.resizes));
        }
    }

    pub fn register(sink: Sink) -> Attach<Window, Logger> {
        di::attach(Logger(sink))
    }
}

mod mod_statusbar {
    use super::core::{Window, WindowMod};
    use super::di::{self, Attach, Create, Mod, Scope};
    use super::{Note, Sink};

    pub struct StatusBar {
        pub segments: Vec<String>,
        pub _note: Note,
    }

    pub struct AttachStatusBar(pub Sink);

    pub struct Attached<K>(pub Scope<StatusBar, K>);

    // Differs from `di`: `Create<StatusBar>` has no index parameter, so neither has this impl.
    impl<C> Mod<Window, C> for AttachStatusBar
    where
        C: Create<StatusBar>,
    {
        type Child = Attached<C::Children>;

        fn attach(&self, _window: &mut Window, cx: &C) -> Self::Child {
            Attached(cx.create(StatusBar { segments: Vec::new(), _note: Note(self.0.clone(), "statusbar") }))
        }
    }

    impl<K> WindowMod for Attached<K> {
        fn render(&self, _window: &Window, out: &mut String) {
            out.push_str(&format!(" status[{}]", self.0.segments.join(",")));
        }
    }

    // Differs from `di`: only the mod is registered; `StatusBar` is declared by the app.
    pub fn register(sink: Sink) -> Attach<Window, AttachStatusBar> {
        di::attach(AttachStatusBar(sink))
    }
}

mod mod_clock {
    use super::di::{self, Attach, Mod};
    use super::mod_statusbar::StatusBar;
    use super::{Note, Sink};

    pub struct AttachClock(pub Sink);

    impl<C> Mod<StatusBar, C> for AttachClock {
        type Child = Note;

        fn attach(&self, bar: &mut StatusBar, _cx: &C) -> Note {
            bar.segments.push("clock".to_string());
            Note(self.0.clone(), "clock")
        }
    }

    pub fn register(sink: Sink) -> Attach<StatusBar, AttachClock> {
        di::attach(AttachClock(sink))
    }
}

// The app. Differs from `di`: it lists the parent types of every crate it composes.
di::registry! {
    struct App {
        window: core::Window,
        status_bar: mod_statusbar::StatusBar,
    }
}

#[test]
fn editor_scenario() {
    use core::OpenWindow;

    let sink = Sink::default();
    let registry = App::new()
        .with(mod_theme::register())
        .with(mod_logger::register(sink.clone()))
        .with(mod_statusbar::register(sink.clone()))
        .with(mod_clock::register(sink.clone()));

    let mut window = core::open_window(&registry, "main", Note(sink.clone(), "window"));
    assert_eq!(window.render(), "main 800x600 dark resizes=0 status[clock]");
    window.resize(1024, 768);
    window.resize(640, 480);
    assert_eq!(window.render(), "main 640x480 dark resizes=2 status[clock]");
    drop(window);
    assert_eq!(*sink.borrow(), ["clock", "statusbar", "logger: closed after 2 resizes", "window"]);
}

#[test]
fn a_parent_without_mods_is_the_parent() {
    let registry = App::new();
    let window = core::open_window(&registry, "bare", Note(Sink::default(), "window"));
    assert_eq!(size_of_val(&window), size_of::<core::Window>());
    assert_eq!(size_of_val(&registry), 0);
}

#[test]
fn the_registry_type_can_be_written_down() {
    // One type argument per declared parent: that parent's mods, last registered first.
    type Composed = App<(mod_theme::DarkTheme, ()), (mod_clock::AttachClock, ())>;
    let registry: Composed = App::new().with(mod_theme::register()).with(mod_clock::register(Sink::default()));
    let window = core::open_window(&registry, "typed", Note(Sink::default(), "window"));
    assert!(window.dark);
}
