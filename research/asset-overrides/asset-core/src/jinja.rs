//! minijinja glue: an [`Environment`] whose loader is a [`Resolver`] and whose
//! path-join callback implements multi-level extension across layers.

use std::borrow::Cow;
use std::sync::Arc;

use minijinja::{Environment, TemplateSource};

use crate::{Resolver, TemplateName};

/// Builds an environment that loads every template through `resolver`.
///
/// * The loader understands the `@ns/x`, `@!ns/x` and `@ns/x#N` names.
/// * The path-join callback receives the name of the template doing the
///   `extends`/`include` (minijinja passes the current template's name), so a
///   template extending its own logical path is pointed at the next lower
///   layer ([`Resolver::join_template`]).
/// * Each loaded template carries an up-to-date check, so with auto-reload on
///   (minijinja's default) an edited disk override, or an override that
///   appears in a higher layer, is picked up without rebuilding the
///   environment.
pub fn environment(resolver: Arc<Resolver>) -> Environment<'static> {
    let mut env = Environment::new();

    let loader = Arc::clone(&resolver);
    env.set_loader(move |name| {
        let Some((_, source)) = loader.load_template(name) else {
            return Ok(None);
        };
        let stamp = loader.template_stamp(name);
        let check = Arc::clone(&loader);
        let name = name.to_owned();
        Ok(Some(TemplateSource::new(source).with_uptodate_check(
            move || check.template_stamp(&name) == stamp,
        )))
    });

    let join = Arc::clone(&resolver);
    env.set_path_join_callback(move |name, parent| Cow::Owned(join.join_template(name, parent)));

    // Escaping is chosen from the logical path. minijinja sets escaping from
    // the name of the template being rendered or included (an `extends`
    // parent inherits the child's setting). The default callback looks at the
    // raw name's extension, and a pinned name such as "@blog/_byline.html#3"
    // has none, so an override that includes the version below it would
    // render that version unescaped (app check4.minijinja.escape-pitfall).
    env.set_auto_escape_callback(|name| {
        minijinja::default_auto_escape_callback(&TemplateName::parse(name).logical)
    });
    env
}
