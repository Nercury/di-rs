//! The plugins written without `di` behave as the `di` ones do for the same steps.

use std::time::Duration;

use egui_editor::baseline::{
    Autosave, Store, WordCount, Workbench, register_autosave, register_wordcount,
};

fn workbench(store: &Store) -> Workbench {
    let mut workbench = Workbench::default();
    register_wordcount(&mut workbench);
    register_autosave(&mut workbench, store, Duration::from_secs(2));
    workbench
}

#[test]
fn edits_are_counted_and_saved_after_the_delay() {
    let store = Store::default();
    let mut workbench = workbench(&store);
    let egui = egui::Context::default();
    let notes = workbench.open("notes", "a b");

    workbench.edit(notes, 1.0, |text| text.push_str(" c"));
    let open = &workbench.documents()[notes];
    assert_eq!(open.plugin::<WordCount>().unwrap().words, 3);
    assert!(open.plugin::<Autosave>().unwrap().is_dirty());

    workbench.tick(2.0, &egui);
    assert!(store.borrow().is_empty());
    workbench.tick(3.0, &egui);
    assert_eq!(store.borrow()["notes"], "a b c");
}

#[test]
fn closing_saves_and_drops_the_plugin_objects() {
    let store = Store::default();
    let mut workbench = workbench(&store);
    let notes = workbench.open("notes", "");
    workbench.edit(notes, 0.0, |text| text.push_str("unsaved"));

    workbench.close(notes);

    assert_eq!(store.borrow()["notes"], "unsaved");
    assert!(workbench.documents().is_empty());
}

#[test]
fn status_items_are_drawn_by_every_plugin() {
    let store = Store::default();
    let mut workbench = workbench(&store);
    let notes = workbench.open("notes", "one two");
    let egui = egui::Context::default();
    egui.enable_accesskit();

    let mut output = egui.run_ui(egui::RawInput::default(), |ui| {
        ui.horizontal(|ui| workbench.status(notes, ui));
    });

    let nodes = output
        .platform_output
        .accesskit_update
        .take()
        .unwrap()
        .nodes;
    output.drop_without_applying_deltas();
    let mut labels: Vec<_> = nodes
        .iter()
        .filter(|(_, node)| node.role() == egui::accesskit::Role::Label)
        .filter_map(|(_, node)| node.value().map(str::to_string))
        .collect();
    labels.sort();
    assert_eq!(labels, ["2 words", "notes", "saved"]);
}
