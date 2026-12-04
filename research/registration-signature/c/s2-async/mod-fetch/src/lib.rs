//! Loads a dictionary for every window, asynchronously.

#![forbid(unsafe_code)]

use std::convert::Infallible;
use std::fmt::Write;

use di::Cx;
use editor_core::{Render, Window};

pub struct Dictionary {
    pub lang: String,
}

/// Loads the dictionary of `lang`; suspends once on the way.
pub async fn load(lang: &str) -> Dictionary {
    support::yield_now().await;
    Dictionary {
        lang: lang.to_string(),
    }
}

/// The plugin is its own constructor: `lang` is a field, read by `construct`.
pub struct FetchPlugin {
    pub lang: String,
}

impl di::AsyncMod<Window> for FetchPlugin {
    type Child = Dictionary;
    type Error = Infallible;

    async fn construct(&self, _: Cx<'_>, _: &mut Window) -> Result<Dictionary, Infallible> {
        Ok(load(&self.lang).await)
    }
}

impl di::Plugin for FetchPlugin {
    fn register(self, builder: &mut di::Builder) {
        builder.attach_async_mod(self).on::<Render>(|_, _, dictionary, render| {
            let _ = write!(render.out, " dict[{}]", dictionary.lang);
        });
    }
}
