//! A plugin that sets the window's theme when the workbench is created and adds a Dark mode
//! switch to the View menu.
//!
//! There is one workbench, so this is app-wide state; `di` adds nothing here beyond keeping the
//! base crate unaware of the plugin.

#![forbid(unsafe_code)]

use di::Scope;
use editor_core::{Menu, Workbench, WorkbenchMenu};
use egui::Theme;

/// The theme the user chose.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThemeChoice {
    pub dark: bool,
}

impl ThemeChoice {
    fn apply(self, workbench: &Workbench) {
        workbench
            .egui
            .set_theme(if self.dark { Theme::Dark } else { Theme::Light });
    }
}

/// The theme of `workbench`, if this plugin is registered.
pub fn of(workbench: &Scope<Workbench>) -> Option<&ThemeChoice> {
    Scope::child(workbench)
}

/// Starts every workbench in the dark theme if `dark`, in the light one otherwise.
pub struct ThemePlugin {
    pub dark: bool,
}

impl di::Plugin for ThemePlugin {
    fn register(self, builder: &mut di::Builder) {
        let ThemePlugin { dark } = self;
        builder
            .attach(move |_, workbench: &mut Workbench| {
                let choice = ThemeChoice { dark };
                choice.apply(workbench);
                choice
            })
            .on_mut::<WorkbenchMenu>(|_, workbench, choice, menu| {
                if menu.menu == Menu::View
                    && menu.ui.checkbox(&mut choice.dark, "Dark mode").changed()
                {
                    choice.apply(workbench);
                }
            });
    }
}
