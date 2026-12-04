//! A set of mods that is only known at run time (read from a config file, loaded as plugins)
//! cannot be a type. What the static design can do is host a runtime list as one mod: that mod
//! pays for boxing and `dyn` calls, the statically composed mods around it do not.
//!
//! Left open: the boxed mods get no registry access (a `dyn` trait cannot be generic over the
//! registry type), so they cannot create parents that have mods of their own.

use core::{OpenWindow, Theme, Window, WindowMod};
use di::{Mod, Registry};

/// A mod of `Window` chosen at run time.
trait Plugin {
    fn attach(&self, window: &mut Window) -> Box<dyn WindowMod>;
}

/// The static mod that hosts the runtime list.
struct Plugins(Vec<Box<dyn Plugin>>);

/// Its child: the plugins' children, behind `dyn`.
struct PluginChildren(Vec<Box<dyn WindowMod>>);

impl<C> Mod<Window, C> for Plugins {
    type Child = PluginChildren;

    fn attach(&self, window: &mut Window, _cx: &C) -> PluginChildren {
        PluginChildren(self.0.iter().map(|plugin| plugin.attach(window)).collect())
    }
}

impl WindowMod for PluginChildren {
    fn resized(&mut self, window: &mut Window) {
        for child in &mut self.0 {
            child.resized(window);
        }
    }

    fn render(&self, window: &Window, out: &mut String) {
        for child in &self.0 {
            child.render(window, out);
        }
    }
}

struct Dark;

impl Plugin for Dark {
    fn attach(&self, window: &mut Window) -> Box<dyn WindowMod> {
        window.theme = Theme::Dark;
        Box::new(())
    }
}

struct Badge(String);

impl Plugin for Badge {
    fn attach(&self, _window: &mut Window) -> Box<dyn WindowMod> {
        struct Shown(String);
        impl WindowMod for Shown {
            fn render(&self, _window: &Window, out: &mut String) {
                out.push_str(&format!(" badge[{}]", self.0));
            }
        }
        Box::new(Shown(self.0.clone()))
    }
}

#[test]
fn a_runtime_list_of_mods_is_hosted_by_one_static_mod() {
    // Which plugins exist is decided by data.
    let names = ["dark", "badge:beta", "unknown"];
    let plugins: Vec<Box<dyn Plugin>> = names
        .iter()
        .filter_map(|name| match name.split_once(':') {
            None if *name == "dark" => Some(Box::new(Dark) as Box<dyn Plugin>),
            Some(("badge", text)) => Some(Box::new(Badge(text.to_string())) as Box<dyn Plugin>),
            _ => None,
        })
        .collect();

    let registry = Registry::new()
        .with(core::register())
        .with(mod_logger::register(None))
        .with(di::attach::<Window, _>(Plugins(plugins)));

    let mut window = core::open_window(&registry, "main");
    window.resize(1, 2);
    assert_eq!(window.render(), "main 1x2 dark resizes=1 badge[beta]");
}
