//! The editor's window driven headless, through clicks, keys and typed text.

mod harness;

use egui::accesskit::Role;
use egui::{Key, Modifiers, Theme};
use harness::{AUTOSAVE_DELAY, Harness, registry, registry_with};
use plugin_autosave::{Settings, Store};

const WELCOME_WORDS: &str = "15 words";

#[test]
fn opens_with_the_welcome_document_and_the_plugins_status_items() {
    let store = Store::in_memory();
    let registry = registry(&store);
    let editor = Harness::new(&registry);

    assert!(editor.shows(Role::Button, "welcome.txt"), "the tab");
    assert!(editor.shows(Role::Label, "welcome.txt"), "the status bar");
    assert!(editor.shows(Role::Label, WELCOME_WORDS));
    assert!(editor.shows(Role::Label, "saved"));
    // plugin-theme's constructor ran when the workbench was created.
    assert_eq!(editor.egui.theme(), Theme::Dark);
    // No find panel until it is asked for.
    assert!(!editor.shows(Role::Label, "0 matches"));
}

#[test]
fn typing_updates_the_count_and_autosaves_after_the_delay() {
    let store = Store::in_memory();
    let registry = registry(&store);
    let mut editor = Harness::new(&registry);

    editor.click(Role::MultilineTextInput, "Document text");
    editor.type_text("two more");
    assert!(editor.value("Document text").contains("two more"));
    assert!(editor.shows(Role::Label, "17 words"));
    assert!(editor.shows(Role::Label, "unsaved"));

    editor.wait(1.0);
    assert!(editor.shows(Role::Label, "unsaved"));
    assert_eq!(store.saves(), 0);

    editor.wait(1.5);
    assert!(editor.shows(Role::Label, "saved"));
    let saved = store.get("welcome.txt").expect("autosaved");
    assert!(saved.contains("two more"));
}

#[test]
fn closing_a_tab_saves_it_and_drops_its_state() {
    let store = Store::in_memory();
    let registry = registry(&store);
    let mut editor = Harness::new(&registry);

    editor.click(Role::MultilineTextInput, "Document text");
    editor.type_text("unsaved words");
    editor.menu("File", "Close");

    // Saved at once by the Closing hook, before the delay ran out.
    assert!(store.get("welcome.txt").unwrap().contains("unsaved words"));
    assert!(editor.app.workbench().documents().is_empty());
    assert!(editor.shows(Role::Label, "No document"));
}

#[test]
fn the_find_panel_keeps_a_query_per_document() {
    let store = Store::in_memory();
    let registry = registry(&store);
    let mut editor = Harness::new(&registry);

    // Ctrl+F opens the panel and focuses its field.
    editor.press(Key::F, Modifiers::COMMAND);
    editor.type_text("plugin");
    assert_eq!(editor.value("Find query"), "plugin");
    assert!(editor.shows(Role::Label, "1 matches"));

    // A new document has a find state of its own, closed.
    editor.menu("File", "New");
    assert!(editor.shows(Role::Button, "untitled"));
    assert!(!editor.shows(Role::Label, "1 matches"));
    editor.menu("Edit", "Find Ctrl+F");
    assert_eq!(editor.value("Find query"), "");

    // Back on the first tab its query is still there.
    editor.click_button("welcome.txt");
    assert_eq!(editor.value("Find query"), "plugin");
    assert!(editor.shows(Role::Label, "1 matches"));
}

#[test]
fn uppercase_from_a_menu_reaches_the_other_plugins() {
    let store = Store::in_memory();
    let registry = registry(&store);
    let mut editor = Harness::new(&registry);
    editor.press(Key::F, Modifiers::COMMAND);
    editor.type_text("DI");
    assert!(editor.shows(Role::Label, "0 matches"));

    editor.menu("Edit", "Uppercase");

    assert!(
        editor
            .value("Document text")
            .starts_with("WELCOME TO THE DI EDITOR")
    );
    // plugin-texttools set `edited` in the menu's arguments, so the workbench emitted Edited:
    // the autosave and the find panel saw the change.
    assert!(editor.shows(Role::Label, "unsaved"));
    // "DI" in "THE DI" and in both "EDITOR"s.
    assert!(editor.shows(Role::Label, "3 matches"));
}

#[test]
fn a_document_opened_by_a_plugin_gets_every_plugin() {
    let store = Store::in_memory();
    let registry = registry(&store);
    let mut editor = Harness::new(&registry);

    editor.menu("File", "New scratch note");

    assert!(editor.shows(Role::Button, "scratch"));
    assert!(editor.shows(Role::Label, "0 words"));
    let scratch = editor.app.workbench().active().unwrap();
    assert_eq!(scratch.title, "scratch");
    assert!(plugin_find::of(scratch).is_some());
    assert!(plugin_autosave::of(scratch).is_some());
}

#[test]
fn save_all_saves_every_document() {
    let store = Store::in_memory();
    let registry = registry(&store);
    let mut editor = Harness::new(&registry);
    editor.click(Role::MultilineTextInput, "Document text");
    editor.type_text("first");
    editor.menu("File", "New");
    editor.click(Role::MultilineTextInput, "Document text");
    editor.type_text("second");

    editor.menu("File", "Save all");

    assert_eq!(store.saves(), 2);
    assert_eq!(store.get("untitled").unwrap(), "second");
    assert!(store.get("welcome.txt").unwrap().contains("first"));
    assert!(editor.shows(Role::Label, "saved"));
}

#[test]
fn dark_mode_can_be_switched_off_in_the_view_menu() {
    let store = Store::in_memory();
    let registry = registry(&store);
    let mut editor = Harness::new(&registry);

    editor.click_button("View");
    editor.click(Role::CheckBox, "Dark mode");

    assert_eq!(editor.egui.theme(), Theme::Light);
    assert!(!plugin_theme::of(editor.app.workbench()).unwrap().dark);
}

#[test]
fn exit_saves_what_is_unsaved() {
    let store = Store::in_memory();
    let registry = registry(&store);
    let mut editor = Harness::new(&registry);
    editor.click(Role::MultilineTextInput, "Document text");
    editor.type_text("at exit");

    editor.app.exit();

    assert!(store.get("welcome.txt").unwrap().contains("at exit"));
}

#[test]
fn a_failed_save_is_shown_in_the_status_bar() {
    // A directory that cannot be created: its parent is a file.
    let file = std::env::temp_dir().join(format!("di-egui-editor-{}", std::process::id()));
    std::fs::write(&file, "").unwrap();
    let store = Store::in_directory(file.join("saves"));
    let registry = registry(&store);
    let mut editor = Harness::new(&registry);

    editor.click(Role::MultilineTextInput, "Document text");
    editor.type_text("x");
    editor.wait(3.0);
    editor.step();
    std::fs::remove_file(&file).unwrap();

    let failed = editor
        .labels()
        .into_iter()
        .find(|label| label.starts_with("save failed: "));
    assert!(failed.is_some(), "{:?}", editor.labels());
    assert!(
        plugin_autosave::of(editor.app.workbench().active().unwrap())
            .unwrap()
            .is_dirty()
    );
    assert_eq!(store.saves(), 0);
}

#[test]
fn the_autosave_delay_set_in_the_view_menu_reaches_every_document() {
    let store = Store::in_memory();
    let settings = Settings::new(AUTOSAVE_DELAY);
    let registry = registry_with(&store, &settings);
    let mut editor = Harness::new(&registry);

    editor.click_button("View");
    // A click on the middle of the slider's rail sets the middle of its range.
    // egui gives the slider no name in the AccessKit tree; it is the only one in the menu.
    editor.click_only(Role::Slider);
    let delay = settings.delay().as_secs_f64();
    assert!((4.0..=6.0).contains(&delay), "{delay}");

    editor.press(Key::Escape, Modifiers::NONE);
    editor.click(Role::MultilineTextInput, "Document text");
    editor.type_text("later");
    editor.wait(AUTOSAVE_DELAY.as_secs_f64() + 0.5);
    assert!(editor.shows(Role::Label, "unsaved"));
    editor.wait(delay);
    assert!(editor.shows(Role::Label, "saved"));
}

#[test]
fn a_document_in_a_window_of_its_own_tells_the_other_plugins_about_edits() {
    let store = Store::in_memory();
    let registry = registry(&store);
    let mut editor = Harness::new(&registry);
    editor.menu("Edit", "Open in window");
    // A second tab: the window stays open while its document is in the background.
    editor.menu("File", "New");

    // Without a native backend egui embeds the viewport as a window inside the main one.
    editor.click(Role::MultilineTextInput, "welcome.txt window text");
    editor.type_text("from the window");

    let welcome = &editor.app.workbench().documents()[0];
    assert!(welcome.text.contains("from the window"));
    assert_eq!(plugin_wordcount::of(welcome).unwrap().words, 18);
    assert!(plugin_autosave::of(welcome).unwrap().is_dirty());

    // Closing the tab drops the window state with it, and the window goes. (Closed through
    // the workbench: the embedded window covers the menu bar.)
    let cx = editor.app.cx();
    let id = welcome.id;
    editor.app.workbench_mut().close(cx, id);
    editor.step();
    assert!(!editor.shows(Role::MultilineTextInput, "welcome.txt window text"));
    assert!(
        store
            .get("welcome.txt")
            .unwrap()
            .contains("from the window")
    );
}
