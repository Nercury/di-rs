//! minijinja glue: an [`Environment`] whose loader serves the registry's
//! templates, plus two template functions over the registry.
//!
//! * `hook(name, **vars)` renders every enabled contribution of `name`, in
//!   registry order, and returns the concatenation as a safe string.
//! * `hook_items(name)` returns the same contributions as a list of maps
//!   (`hook`, `name`, `priority`, `feature`, `template`) for a template that
//!   includes them itself:
//!   `{% for hookable in hook_items("x") %}{% include hookable.template %}{% endfor %}`.
//!
//! minijinja has no custom tags (Twig Hooks adds a `{% hook %}` tag), so a
//! global function or a loop over `include` are the extension points.
//!
//! What `hook()` has to do that `include` gets for free:
//!
//! * Return [`Value::from_safe_string`]. A plain string is escaped again by
//!   the calling HTML template, which turns the fragment markup into text.
//! * Refuse fragments that would not escape. Each fragment is rendered as its
//!   own template, with the auto-escape mode its own name selects; a fragment
//!   whose name does not end in `.html` would print `<script>` from a
//!   variable verbatim into an HTML page, and marking its output safe would
//!   hide that. Both functions compare the caller's mode with the fragment's
//!   and fail on HTML caller vs non-HTML fragment.
//! * Pass context explicitly. A fragment renders with a fresh context: the
//!   caller's variables (minus environment globals), overridden by the
//!   keyword arguments, plus `hookable` (its own entry). Sylius Twig Hooks
//!   passes the caller's variables by default too.
//! * Guard recursion. minijinja counts recursion depth per render, and each
//!   fragment render starts a new one, so a fragment that renders its own
//!   hook recurses until the thread's stack overflows (the app checks this in
//!   a child process). `hook()` carries the chain of active hooks in a hidden
//!   context variable and fails on re-entry. `include` stays inside one
//!   render and hits minijinja's recursion limit instead.

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use minijinja::value::Kwargs;
use minijinja::{
    AutoEscape, Environment, Error, ErrorKind, State, Template, TemplateSource, Value,
};

use crate::{Entry, Registry};

/// Context variable holding the hooks being rendered, outermost first.
pub const CHAIN_VAR: &str = "__hook_chain";

/// Where templates come from: an optional directory of overrides
/// (`<root>/<namespace>/<path>` serves `@<namespace>/<path>`), then the
/// templates the registry knows.
struct Layers {
    registry: Arc<Registry>,
    disk: Option<PathBuf>,
}

impl Layers {
    /// Maps `@ns/rel` below the disk root, rejecting anything that could
    /// leave it (`..`, absolute paths, drive prefixes).
    fn disk_file(&self, logical: &str) -> Option<PathBuf> {
        let root = self.disk.as_ref()?;
        let (namespace, rel) = logical.strip_prefix('@')?.split_once('/')?;
        let rel = Path::new(rel);
        let safe = !namespace.is_empty()
            && !namespace.contains(['/', '\\', '.'])
            && rel.components().all(|c| matches!(c, Component::Normal(_)));
        safe.then(|| root.join(namespace).join(rel))
    }

    /// Modification time of the disk override, `None` if there is none.
    fn stamp(&self, logical: &str) -> Option<SystemTime> {
        std::fs::metadata(self.disk_file(logical)?)
            .ok()?
            .modified()
            .ok()
    }

    fn load(self: &Arc<Self>, name: &str) -> Result<Option<TemplateSource>, Error> {
        let mut source = None;
        if let Some(path) = self.disk_file(name) {
            match std::fs::read_to_string(&path) {
                Ok(text) => source = Some(text),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => {
                    return Err(Error::new(
                        ErrorKind::TemplateNotFound,
                        format!("cannot read override {}", path.display()),
                    )
                    .with_source(e));
                }
            }
        }
        let source = match source {
            Some(text) => text,
            None => match self.registry.template(name) {
                Some(t) => t.source.to_owned(),
                None => return Ok(None),
            },
        };
        let source = TemplateSource::new(source);
        if self.disk.is_none() {
            // Embedded templates never change: no up-to-date check, loaded once.
            return Ok(Some(source));
        }
        // With a disk layer, every lookup (auto-reload is on by default)
        // stats the override path: a new, edited or deleted override reloads.
        let stamp = self.stamp(name);
        let layers = Arc::clone(self);
        let name = name.to_owned();
        Ok(Some(
            source.with_uptodate_check(move || layers.stamp(&name) == stamp),
        ))
    }
}

/// An environment that loads every template through the registry, with
/// `disk` (if given) as an override directory in front of it, and with the
/// `hook()` and `hook_items()` functions installed. Auto-escaping keeps
/// minijinja's default: chosen from the logical name's extension.
pub fn environment(registry: Arc<Registry>, disk: Option<PathBuf>) -> Environment<'static> {
    let mut env = Environment::new();
    let layers = Arc::new(Layers {
        registry: Arc::clone(&registry),
        disk,
    });
    env.set_loader(move |name| layers.load(name));
    install(&mut env, registry);
    env
}

/// Installs `hook()` and `hook_items()` over `registry` into `env`.
pub fn install(env: &mut Environment<'_>, registry: Arc<Registry>) {
    let r = Arc::clone(&registry);
    env.add_function("hook", move |state: &State, hook: &str, vars: Kwargs| {
        render_hook(&r, state, hook, &vars)
    });
    env.add_function("hook_items", move |state: &State, hook: &str| {
        hook_items(&registry, state, hook)
    });
}

fn entries<'r>(registry: &'r Registry, hook: &str) -> Result<&'r [Entry], Error> {
    registry.entries(hook).ok_or_else(|| {
        Error::new(
            ErrorKind::InvalidOperation,
            format!("unknown hook \"{hook}\": no linked feature declares it"),
        )
    })
}

fn hookable(e: &Entry) -> Value {
    minijinja::context! {
        hook => e.hook,
        name => e.name,
        priority => e.priority,
        feature => e.feature,
        template => e.template,
    }
}

/// Fails if the caller escapes HTML and the fragment would not.
fn check_escape(state: &State, fragment: &Template<'_, '_>, e: &Entry) -> Result<(), Error> {
    let caller = state.auto_escape();
    let own = fragment.new_state().auto_escape().clone();
    if *caller == AutoEscape::Html && own != AutoEscape::Html {
        return Err(Error::new(
            ErrorKind::InvalidOperation,
            format!(
                "hook \"{}\": contribution \"{}\" uses template \"{}\", which renders with auto-escape {own:?} inside a template that escapes HTML",
                e.hook, e.name, e.template
            ),
        ));
    }
    Ok(())
}

/// The caller's variables except environment globals and `loop`.
fn caller_vars(state: &State) -> BTreeMap<String, Value> {
    let env = state.env();
    let mut vars = BTreeMap::new();
    for name in state.known_variables() {
        if name == "loop" || env.globals().any(|(g, _)| g == name) {
            continue;
        }
        if let Some(value) = state.lookup(&name) {
            vars.insert(name.into_owned(), value);
        }
    }
    vars
}

fn render_hook(
    registry: &Registry,
    state: &State,
    hook: &str,
    vars: &Kwargs,
) -> Result<Value, Error> {
    let entries = entries(registry, hook)?;
    let mut chain: Vec<Value> = state
        .lookup(CHAIN_VAR)
        .and_then(|v| v.try_iter().ok().map(Iterator::collect))
        .unwrap_or_default();
    if chain.iter().any(|h| h.as_str() == Some(hook)) {
        let path: Vec<String> = chain
            .iter()
            .map(|h| h.to_string())
            .chain([hook.to_owned()])
            .collect();
        return Err(Error::new(
            ErrorKind::InvalidOperation,
            format!("hook cycle: {}", path.join(" -> ")),
        ));
    }
    chain.push(Value::from(hook));

    let mut base = caller_vars(state);
    for key in vars.args() {
        base.insert(key.to_owned(), vars.peek::<Value>(key)?);
    }
    base.insert(CHAIN_VAR.to_owned(), Value::from(chain));

    let mut out = String::new();
    for (i, e) in entries.iter().enumerate() {
        // Loading and rendering errors (an override with a syntax error, an
        // undefined attribute) name the hook and contribution, then the cause.
        let failed = |err: Error| {
            Error::new(
                ErrorKind::InvalidOperation,
                format!(
                    "hook \"{hook}\": contribution \"{}\" ({}) failed",
                    e.name, e.template
                ),
            )
            .with_source(err)
        };
        let fragment = state.env().get_template(e.template).map_err(failed)?;
        check_escape(state, &fragment, e)?;
        let mut ctx = base.clone();
        ctx.insert("hookable".to_owned(), hookable(e));
        // A map value. (`Value::from_iter` over pairs would build a list of
        // tuples, and every variable would silently render as undefined.)
        let html = fragment.render(Value::from(ctx)).map_err(failed)?;
        // One newline between fragments, as Twig Hooks joins hookables with
        // PHP_EOL.
        if i > 0 {
            out.push('\n');
        }
        out.push_str(&html);
    }
    Ok(Value::from_safe_string(out))
}

fn hook_items(registry: &Registry, state: &State, hook: &str) -> Result<Value, Error> {
    let entries = entries(registry, hook)?;
    let mut items = Vec::with_capacity(entries.len());
    for e in entries {
        let fragment = state.env().get_template(e.template)?;
        check_escape(state, &fragment, e)?;
        items.push(hookable(e));
    }
    Ok(Value::from(items))
}
