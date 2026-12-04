//! The base crate the wrong turns are taken against: the `Window` of the crate docs' first
//! example, with the same two events.

use di::{Event, EventMut};

pub struct Window {
    pub title: String,
    pub size: (u32, u32),
    pub dark: bool,
}

impl Window {
    pub fn new(title: &str) -> Window {
        Window {
            title: title.to_string(),
            size: (800, 600),
            dark: false,
        }
    }
}

pub struct Resized;

impl EventMut for Resized {
    type Parent = Window;
    type Args<'a> = (u32, u32);
}

pub struct Render;

impl Event for Render {
    type Parent = Window;
    type Args<'a> = &'a mut String;
}

pub struct Logger {
    pub resizes: u32,
}
