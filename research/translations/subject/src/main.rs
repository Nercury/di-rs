//! What each library's blog feature sees at runtime, one line per library.
//! `probe -- rebuild` and `probe -- fail` edit or break locale files, rebuild
//! this binary with cargo, run it and compare the lines:
//!
//! ```text
//! LIB <library> en=<blog-read-more in en> fr=<blog-read-more asked for in fr> locales=<locales the library knows>
//! LIB <library> error=<message>    loading failed with an error value
//! LIB <library> panic=<message>    loading panicked
//! ```
//!
//! No locale ships `fr`, so `fr` shows the fallback text until a probe adds
//! an `fr` file. Each library is driven through its blog crate, the way the
//! feature itself would use it.
#![forbid(unsafe_code)]

use std::any::Any;
use std::panic::{self, AssertUnwindSafe};

use catalogue::{Chain, Stack};
use fluent_templates::Loader;
use i18n_embed::LanguageLoader;
use unic_langid::{LanguageIdentifier, langid};

fn panic_text(payload: &(dyn Any + Send)) -> String {
    payload
        .downcast_ref::<String>()
        .cloned()
        .or_else(|| payload.downcast_ref::<&str>().map(|s| (*s).to_owned()))
        .unwrap_or_default()
}

fn line(lib: &str, f: impl FnOnce() -> Result<String, String>) {
    let out = match panic::catch_unwind(AssertUnwindSafe(f)) {
        Ok(Ok(s)) => s,
        Ok(Err(e)) => format!("error={e:?}"),
        Err(payload) => format!("panic={:?}", panic_text(&*payload)),
    };
    println!("LIB {lib} {out}");
}

fn sorted(mut v: Vec<String>) -> String {
    v.sort();
    v.dedup();
    v.join(",")
}

fn main() {
    // Panics are reported on stdout by `line`; keep stderr quiet.
    panic::set_hook(Box::new(|_| {}));
    let (en, fr) = (langid!("en"), langid!("fr"));

    // This build's catalogue: the file list is the one written in
    // feature-blog's source, parse errors are returned by `Stack::base`.
    line("fluent-bundle", || {
        let stack = Stack::new().base(feature_blog::catalogue()).map_err(|e| e.to_string())?;
        let available: Vec<LanguageIdentifier> = stack.locales().into_iter().collect();
        let read_more = |requested: &LanguageIdentifier| {
            let order = catalogue::negotiate(std::slice::from_ref(requested), &available, &en);
            let built: Vec<_> = order.iter().map(|l| stack.bundle(l)).collect();
            Chain::new(built.iter().map(|b| &b.bundle))
                .format("blog-read-more", None)
                .map(|f| f.value.into_owned())
                .unwrap_or_else(|| "<missing>".into())
        };
        Ok(format!(
            "en={:?} fr={:?} locales={}",
            read_more(&en),
            read_more(&fr),
            sorted(available.iter().map(ToString::to_string).collect())
        ))
    });

    line("fluent-templates", || {
        let loader = &*fluent_templates_blog::LOCALES;
        Ok(format!(
            "en={:?} fr={:?} locales={}",
            loader.lookup(&en, "blog-read-more"),
            loader.lookup(&fr, "blog-read-more"),
            sorted(loader.locales().map(ToString::to_string).collect())
        ))
    });

    line("i18n-embed", || {
        let loader = &*i18n_embed_blog::LOADER;
        let en_text = i18n_embed_blog::read_more();
        let locales = loader
            .available_languages(&i18n_embed_blog::Localizations)
            .map_err(|e| e.to_string())?;
        i18n_embed::select(loader, &i18n_embed_blog::Localizations, std::slice::from_ref(&fr))
            .map_err(|e| e.to_string())?;
        Ok(format!(
            "en={en_text:?} fr={:?} locales={}",
            i18n_embed_blog::read_more(),
            sorted(locales.iter().map(ToString::to_string).collect())
        ))
    });

    line("rust-i18n", || {
        Ok(format!(
            "en={:?} fr={:?} locales={}",
            rust_i18n_blog::read_more("en"),
            rust_i18n_blog::read_more("fr"),
            sorted(rust_i18n_blog::locales().into_iter().map(|l| l.into_owned()).collect())
        ))
    });

    // The same YAML files through a crate whose build script registers the
    // locale directory with cargo.
    line("rust-i18n-tracked", || {
        Ok(format!(
            "en={:?} fr={:?} locales={}",
            rust_i18n_blog_tracked::read_more("en"),
            rust_i18n_blog_tracked::read_more("fr"),
            sorted(rust_i18n_blog_tracked::locales().into_iter().map(|l| l.into_owned()).collect())
        ))
    });
}
