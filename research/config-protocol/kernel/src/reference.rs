//! Renders the registered sections as one commented TOML reference, like
//! Symfony's `config:dump-reference`. The input is each section's JSON Schema
//! from schemars, which carries doc comments, serde defaults and the garde
//! rules schemars understands (length, range, required, pattern, inner); custom
//! garde rules and `prefix` do not appear in it.

use serde_json::{Map, Value};

use crate::NodeRule;

pub(crate) struct Section {
    pub key: &'static str,
    pub schema: schemars::Schema,
    pub rules: &'static [(&'static str, NodeRule)],
}

pub(crate) fn render(sections: &[Section]) -> String {
    let keys: Vec<String> = sections.iter().map(|s| format!("`{}`", s.key)).collect();
    let mut out = format!(
        "# Configuration reference for the registered features: {}.\n\
         # Generated from each section type (doc comments, serde defaults, garde\n\
         # rules as schemars reads them) and the features' merge rules.\n\
         # Every value shown is the default.\n",
        keys.join(", ")
    );
    for section in sections {
        let root = section.schema.as_value();
        let defs = root.get("$defs").and_then(Value::as_object);
        let renderer = Renderer {
            defs,
            rules: section.rules,
            section: section.key,
        };
        let defaults = Value::Object(Map::new());
        renderer.table(&mut out, section.key, root, &defaults);
    }
    out
}

struct Renderer<'a> {
    defs: Option<&'a Map<String, Value>>,
    rules: &'static [(&'static str, NodeRule)],
    section: &'static str,
}

impl Renderer<'_> {
    fn resolve<'s>(&'s self, schema: &'s Value) -> &'s Value {
        match schema.get("$ref").and_then(Value::as_str) {
            Some(r) => r
                .strip_prefix("#/$defs/")
                .and_then(|name| self.defs?.get(name))
                .unwrap_or(schema),
            None => schema,
        }
    }

    fn is_struct(&self, schema: &Value) -> bool {
        self.resolve(schema).get("properties").is_some()
    }

    fn map_values<'s>(&'s self, schema: &'s Value) -> Option<&'s Value> {
        let schema = self.resolve(schema);
        schema.get("properties").is_none().then(|| schema.get("additionalProperties"))?
    }

    /// Writes `[path]` with leaf keys first, then nested tables, as TOML needs.
    fn table(&self, out: &mut String, path: &str, schema: &Value, defaults: &Value) {
        let schema = self.resolve(schema);
        out.push('\n');
        if let Some(doc) = schema.get("description").and_then(Value::as_str) {
            comment(out, doc);
        }
        out.push_str(&format!("[{path}]\n"));
        let Some(properties) = schema.get("properties").and_then(Value::as_object) else {
            return;
        };
        let default_of = |name: &str, prop: &Value| {
            defaults
                .get(name)
                .or_else(|| prop.get("default"))
                .cloned()
                .unwrap_or(Value::Null)
        };
        let mut nested = Vec::new();
        for (name, prop) in properties {
            let value = default_of(name, prop);
            let struct_map = self.map_values(prop).is_some_and(|v| self.is_struct(v));
            if self.is_struct(prop) || struct_map {
                nested.push((name, prop, value));
                continue;
            }
            self.describe(out, path, name, prop);
            out.push_str(&format!("{} = {}\n", key(name), toml(&value)));
        }
        for (name, prop, value) in nested {
            let child = format!("{path}.{}", key(name));
            if self.is_struct(prop) {
                self.table(out, &child, prop, &value);
                continue;
            }
            out.push('\n');
            self.describe(out, path, name, prop);
            let item = self.map_values(prop).expect("checked above");
            let entries = value.as_object().filter(|m| !m.is_empty());
            match entries {
                Some(entries) => {
                    for (entry, entry_default) in entries {
                        self.table(out, &format!("{child}.{}", key(entry)), item, entry_default);
                    }
                }
                None => out.push_str(&format!("# [{child}.<name>]\n")),
            }
        }
    }

    fn describe(&self, out: &mut String, path: &str, name: &str, prop: &Value) {
        if let Some(doc) = prop.get("description").and_then(Value::as_str) {
            comment(out, doc);
        }
        comment(out, &self.kind(prop));
        let relative = format!("{path}.{name}");
        let relative = relative
            .strip_prefix(self.section)
            .map(|p| p.trim_start_matches('.'))
            .unwrap_or(&relative);
        for (rule_path, rule) in self.rules {
            if *rule_path == relative {
                comment(
                    out,
                    match rule {
                        NodeRule::Append => "merge: entries from every source are appended",
                        NodeRule::Replace => "merge: the topmost source that sets it replaces it whole",
                    },
                );
            }
        }
    }

    /// Type and constraints of a property, from the schema.
    fn kind(&self, prop: &Value) -> String {
        let schema = self.resolve(prop);
        let inner = |item: &Value| {
            let text = self.kind(item);
            if text.contains(',') { format!("({text})") } else { text }
        };
        if let Some(name) = prop.get("$ref").and_then(Value::as_str) {
            return name.trim_start_matches("#/$defs/").to_string();
        }
        let mut text = match schema.get("type").and_then(Value::as_str) {
            Some("array") => match schema.get("items") {
                Some(items) => format!("list of {}", inner(items)),
                None => "list".to_string(),
            },
            Some("object") => match self.map_values(schema) {
                Some(values) => format!("map of {}", inner(values)),
                None => "table".to_string(),
            },
            Some(ty) => match schema.get("format").and_then(Value::as_str) {
                Some(format) => format!("{ty} ({format})"),
                None => ty.to_string(),
            },
            None => schema
                .get("title")
                .or_else(|| prop.get("$ref"))
                .and_then(Value::as_str)
                .unwrap_or("value")
                .trim_start_matches("#/$defs/")
                .to_string(),
        };
        let bound = |key: &str| schema.get(key).map(|v| v.to_string());
        let mut constraints = Vec::new();
        match (bound("minLength"), bound("maxLength")) {
            (Some(min), Some(max)) => constraints.push(format!("length {min}..={max}")),
            (Some(min), None) => constraints.push(format!("length >= {min}")),
            (None, Some(max)) => constraints.push(format!("length <= {max}")),
            (None, None) => {}
        }
        match (bound("minimum"), bound("maximum")) {
            (Some(min), Some(max)) => constraints.push(format!("{min}..={max}")),
            (Some(min), None) => constraints.push(format!(">= {min}")),
            (None, Some(max)) => constraints.push(format!("<= {max}")),
            (None, None) => {}
        }
        if let Some(min) = bound("minItems") {
            constraints.push(format!("at least {min} item(s)"));
        }
        if let Some(pattern) = schema.get("pattern").and_then(Value::as_str) {
            constraints.push(format!("matches {pattern}"));
        }
        if !constraints.is_empty() {
            text.push_str(&format!(", {}", constraints.join(", ")));
        }
        text
    }
}

fn comment(out: &mut String, text: &str) {
    for line in text.lines() {
        out.push_str(&format!("# {line}\n"));
    }
}

fn key(name: &str) -> String {
    let bare = !name.is_empty()
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-');
    if bare {
        name.to_string()
    } else {
        Value::String(name.to_string()).to_string()
    }
}

/// A JSON value as a TOML value; JSON string escapes are valid TOML escapes.
fn toml(value: &Value) -> String {
    match value {
        Value::Null => "\"\"".to_string(),
        Value::Bool(_) | Value::Number(_) | Value::String(_) => value.to_string(),
        Value::Array(items) => {
            let items: Vec<String> = items.iter().map(toml).collect();
            format!("[{}]", items.join(", "))
        }
        Value::Object(map) if map.is_empty() => "{}".to_string(),
        Value::Object(map) => {
            let items: Vec<String> = map.iter().map(|(k, v)| format!("{} = {}", key(k), toml(v))).collect();
            format!("{{ {} }}", items.join(", "))
        }
    }
}
