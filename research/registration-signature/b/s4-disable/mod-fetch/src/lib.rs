//! Loads a dictionary for every window, asynchronously.

#![forbid(unsafe_code)]

use std::fmt::Write;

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

#[track_caller]
pub fn register(builder: &mut di::Builder, lang: String) {
    builder
        .attach_async(async move |_, _: &mut Window| load(&lang).await)
        .on::<Render>(|_, _, dictionary, render| {
            let _ = write!(render.out, " dict[{}]", dictionary.lang);
        });
}
