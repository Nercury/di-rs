//! Opens the editor in a window. See the crate documentation of `egui_editor`.

#![forbid(unsafe_code)]

use std::time::Duration;

use egui_editor::{EditorApp, register_all};
use plugin_autosave::{Settings, Store};

fn main() -> eframe::Result {
    let store = Store::in_directory(std::env::temp_dir().join("di-egui-editor"));
    let mut builder = di::Builder::new();
    let autosave = Settings::new(Duration::from_secs(2));
    register_all(&mut builder, &store, &autosave);
    let registry = builder.build();
    let cx = registry.cx();
    eframe::run_native(
        "di editor",
        eframe::NativeOptions::default(),
        Box::new(move |creation| Ok(Box::new(EditorApp::new(cx, creation.egui_ctx.clone())))),
    )
}
