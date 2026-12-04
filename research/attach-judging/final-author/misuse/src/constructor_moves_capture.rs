//! Mod author: the constructor gives away what it captured. It runs once per parent, so it has to
//! clone.

use editor_core::{Log, Window};
use mod_logger::Logger;

pub fn register(builder: &mut di::Builder, sink: Option<Log>) {
    #[cfg(not(feature = "constructor_moves_capture"))]
    builder.attach(move |_, _: &mut Window| Logger::new(sink.clone()));
    #[cfg(feature = "constructor_moves_capture")]
    builder.attach(move |_, _: &mut Window| Logger::new(sink));
}
