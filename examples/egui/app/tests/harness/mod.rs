//! Drives the editor's window without opening one: every frame runs through
//! `egui::Context::run_ui` with synthetic input, and widgets are found by their role and label
//! in the AccessKit tree that egui puts out each frame.

#![allow(dead_code)]

use std::time::Duration;

use di::{Builder, Registry};
use egui::accesskit::{Node, Role};
use egui::{Event, Key, Modifiers, PointerButton, Pos2, RawInput, Rect, vec2};
use egui_editor::{EditorApp, register_all};
use plugin_autosave::{Settings, Store};

pub const AUTOSAVE_DELAY: Duration = Duration::from_secs(2);

/// The registry of the editor, with every plugin, saving to `store` after `settings`' delay.
pub fn registry_with(store: &Store, settings: &Settings) -> Registry {
    let mut builder = Builder::new();
    register_all(&mut builder, store, settings);
    builder.build()
}

/// The registry of the editor, with every plugin, saving to `store` after [`AUTOSAVE_DELAY`].
pub fn registry(store: &Store) -> Registry {
    registry_with(store, &Settings::new(AUTOSAVE_DELAY))
}

pub struct Harness<'r> {
    pub app: EditorApp<'r>,
    pub egui: egui::Context,
    /// egui's input time of the next frame, in seconds.
    pub time: f64,
    events: Vec<Event>,
    nodes: Vec<Node>,
}

impl<'r> Harness<'r> {
    /// The editor of `registry`, after its first two frames.
    pub fn new(registry: &'r Registry) -> Harness<'r> {
        let egui = egui::Context::default();
        egui.enable_accesskit();
        let app = EditorApp::new(registry.cx(), egui.clone());
        let mut harness = Harness {
            app,
            egui,
            time: 0.0,
            events: Vec::new(),
            nodes: Vec::new(),
        };
        harness.step();
        harness.step();
        harness
    }

    /// Runs one frame with the events queued so far.
    pub fn step(&mut self) {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(900.0, 600.0))),
            time: Some(self.time),
            events: std::mem::take(&mut self.events),
            ..RawInput::default()
        };
        let mut output = self.egui.run_ui(input, |ui| self.app.show(ui));
        if let Some(update) = output.platform_output.accesskit_update.take() {
            self.nodes = update.nodes.into_iter().map(|(_, node)| node).collect();
        }
        // Nothing is painted: the font textures egui asks to upload are dropped.
        output.drop_without_applying_deltas();
    }

    /// Lets `seconds` pass and runs a frame.
    pub fn wait(&mut self, seconds: f64) {
        self.time += seconds;
        self.step();
    }

    /// The names of every widget of the last frame that has one.
    pub fn labels(&self) -> Vec<String> {
        let mut labels: Vec<String> = self
            .nodes
            .iter()
            .filter_map(|node| name(node).map(str::to_string))
            .collect();
        labels.sort();
        labels
    }

    pub fn shows(&self, role: Role, label: &str) -> bool {
        self.nodes
            .iter()
            .any(|node| node.role() == role && name(node) == Some(label))
    }

    /// The value of the text field labelled `label`.
    pub fn value(&self, label: &str) -> String {
        self.node(Role::TextInput, label)
            .or_else(|| self.node(Role::MultilineTextInput, label))
            .and_then(|node| node.value().map(str::to_string))
            .unwrap_or_else(|| self.missing("a text field", label))
    }

    /// Clicks the widget of `role` labelled `label`, and runs a frame after the click.
    pub fn click(&mut self, role: Role, label: &str) {
        let node = self.node(role, label);
        let node = node.unwrap_or_else(|| self.missing(&format!("{role:?}"), label));
        self.click_node(&node.clone());
    }

    /// Clicks the only widget of `role` in the window, named or not.
    pub fn click_only(&mut self, role: Role) {
        let mut nodes = self.nodes.iter().filter(|node| node.role() == role);
        let node = nodes
            .next()
            .unwrap_or_else(|| self.missing(&format!("{role:?}"), ""));
        assert!(nodes.next().is_none(), "more than one {role:?}");
        self.click_node(&node.clone());
    }

    fn click_node(&mut self, node: &Node) {
        let bounds = node.bounds().expect("a widget has bounds");
        let at = Pos2::new(
            ((bounds.x0 + bounds.x1) / 2.0) as f32,
            ((bounds.y0 + bounds.y1) / 2.0) as f32,
        );
        let button = |pressed| Event::PointerButton {
            pos: at,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        self.events.push(Event::PointerMoved(at));
        self.events.push(button(true));
        self.step();
        self.events.push(button(false));
        self.step();
        self.step();
    }

    pub fn click_button(&mut self, label: &str) {
        self.click(Role::Button, label);
    }

    /// Opens the menu `menu` and clicks its entry `entry`.
    pub fn menu(&mut self, menu: &str, entry: &str) {
        self.click_button(menu);
        self.click_button(entry);
    }

    /// Types `text` into the widget that has the keyboard focus, and runs a frame after it:
    /// the status bar is drawn before the text area, so it shows a change one frame later.
    pub fn type_text(&mut self, text: &str) {
        self.events.push(Event::Text(text.to_string()));
        self.step();
        self.step();
    }

    /// Presses and releases `key` with `modifiers`.
    pub fn press(&mut self, key: Key, modifiers: Modifiers) {
        for pressed in [true, false] {
            self.events.push(Event::Key {
                key,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers,
            });
        }
        self.step();
        self.step();
    }

    fn node(&self, role: Role, label: &str) -> Option<&Node> {
        self.nodes
            .iter()
            .find(|node| node.role() == role && name(node) == Some(label))
    }

    fn missing(&self, what: &str, label: &str) -> ! {
        let widgets: Vec<_> = self
            .nodes
            .iter()
            .filter_map(|node| Some((node.role(), name(node)?)))
            .collect();
        panic!("no {what} labelled {label:?}; the widgets are {widgets:?}")
    }
}

/// What names a widget: a label's text, the label of anything else.
fn name(node: &Node) -> Option<&str> {
    match node.role() {
        Role::Label => node.value(),
        _ => node.label(),
    }
}
