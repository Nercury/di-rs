//! `--format json`: records are printed as one JSON object per line.
//!
//! The format name is registered on `Cli`, so that `--format` accepts it; the rendering is a
//! hook of `Render` that has no per-run state.

use std::io::Write;

use tool_core::{Cli, Invocation, Render};

/// Adds the `json` format.
pub struct JsonPlugin;

impl di::Plugin for JsonPlugin {
    fn register(self, builder: &mut di::Builder) {
        builder.attach(|_, cli: &mut Cli| cli.format("json"));
        builder.on_mut::<Render>(|_, invocation: &mut Invocation, render| {
            if render.written || invocation.format() != "json" {
                return;
            }
            let fields: Vec<String> = render
                .record
                .fields
                .iter()
                .map(|(name, value)| format!("{}:{}", quote(name), quote(value)))
                .collect();
            let _ = writeln!(invocation.out, "{{{}}}", fields.join(","));
            render.written = true;
        });
    }
}

fn quote(text: &str) -> String {
    let mut quoted = String::with_capacity(text.len() + 2);
    quoted.push('"');
    for c in text.chars() {
        match c {
            '"' => quoted.push_str("\\\""),
            '\\' => quoted.push_str("\\\\"),
            '\n' => quoted.push_str("\\n"),
            c if c.is_control() => quoted.push_str(&format!("\\u{:04x}", c as u32)),
            c => quoted.push(c),
        }
    }
    quoted.push('"');
    quoted
}
