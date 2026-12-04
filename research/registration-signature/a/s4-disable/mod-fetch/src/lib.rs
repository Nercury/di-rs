//! Loads a dictionary for every window. A constructor cannot be async under this di: it blocks
//! the thread on the load, also when the window is created inside an async task.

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
        .attach(move |_, _: &mut Window| support::block_on(load(&lang)))
        .on::<Render>(|_, _, dictionary, render| {
            let _ = write!(render.out, " dict[{}]", dictionary.lang);
        });
}
