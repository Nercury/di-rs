//! Research build: several features contributing fragments to one named
//! template slot ("hook"), Sylius Twig Hooks style, with minijinja 3.1 and
//! linkme 0.3.38. Each contribution has a name and a priority; the app
//! disables, replaces or adds contributions by name; the order on the page
//! comes from (priority, name), never from link order.
//!
//! Crates (edition 2024, `#![forbid(unsafe_code)]` in every crate):
//!
//! * `hooks-core`: `Contribution`, `HookDecl`, `TemplateFile`; registration
//!   through the linkme slices or explicit `Feature` tables; the app's
//!   `Edits`; `Registry::build` (validation, all errors at once, render
//!   order); `assert_unique` (the duplicate rule as a const assertion); and
//!   `jinja`: the `hook()` / `hook_items()` functions and a loader over the
//!   registry with an optional disk override layer.
//! * `feature-blog`: `@blog/post.html` renders the hooks `blog.post.head`
//!   (asset tags) and `blog.post.sidebar` (fragments) and contributes to
//!   both. `@blog/post_include.html` is the same page as a `hook_items()` +
//!   `{% include %}` loop.
//! * `feature-comments`, `feature-related`: contribute to both hooks by hook
//!   name, without depending on feature-blog.
//! * `feature-dup`: repeats the name `comments`; linked only by the
//!   duplicate checks.
//! * `app-config`: the app's edits (disable `popular` and `related_js`,
//!   replace `comments` keeping its priority, add `newsletter` at 200), its
//!   two templates and the page data. Shared with size-probe.
//! * `app` (this crate): checks 1, 3a, 4 and 5 in process. `src/bin`:
//!   `order_fwd` / `order_rev` / `symbol_order` (check 2), `dup_linked`
//!   (check 3b).
//! * `fixtures/dup-const-ok` and `fixtures/dup-const-fail`: control pair for
//!   the compile-time duplicate check; the second must not compile and is
//!   not a default member.
//! * `size-probe`: one binary per variant for check 6. `runner`: drives the
//!   nested cargo builds of checks 2, 3b and 6 (see its crate doc).
//!
//! Commands (from this directory; each prints PASS/FAIL/RESULT lines and a
//! final SUMMARY line, and exits non-zero on a FAIL):
//!
//! ```text
//! cargo +stable run -p app                   checks 1, 3a, 4, 5 with debug_assertions (live reload)
//! cargo +stable run -p app --release         the same in release; check 5 shows the disk layer off
//! cargo +stable run -p runner -- app         both runs above
//! cargo +stable run -p runner -- order       check 2: linkme vs explicit, dev / release / fat LTO, two `use` orders
//! cargo +stable run -p runner -- fixtures    check 3b: duplicate name as compile error (const) and startup error (linkme)
//! cargo +stable run -p runner -- size        check 6: sizes and a size breakdown from MSVC link maps
//! cargo +stable run -p runner                all of the above
//! cargo +stable run -p runner -- --toolchain nightly   all of the above, nested builds on nightly
//! ```
//!
//! What the lines establish (stable 1.100 and nightly 1.102, Windows MSVC):
//!
//! 1. `hook(name, **vars)`, a minijinja global function, renders each
//!    enabled contribution of the hook as its own template (caller's
//!    variables + keyword arguments + `hookable`) and returns one safe
//!    string. The sidebar comes out as author (300), newsletter (200, app),
//!    comments (100, replaced by the app), related (100, after comments by
//!    name), recent_comments (10). A `hook_items()` loop with a dynamic
//!    `{% include %}` renders byte-identical HTML. minijinja has no custom
//!    tags; what can render a slot is a function, a global object or a
//!    dynamic `include`.
//!    A fragment that renders its own hook overflows the stack (exit
//!    0xC00000FD) under an unguarded hook function, because minijinja's
//!    recursion limit (500, about 10 per include) counts per render and each
//!    fragment is a new render; `hook()` tracks active hooks in a hidden
//!    context variable and reports the cycle. Through `include` the same
//!    cycle stops at minijinja's limit after 45 levels.
//! 2. The raw linkme slice order changes with `use` order and profile: in
//!    dev and release the feature crates appear in reverse of the order the
//!    binary first names them (rustc passes crates to the linker in reverse
//!    postorder of crate numbers, assigned as names resolve); under fat LTO
//!    rustc merges bitcode modules sorted by name, so crates appear
//!    alphabetically. Within a crate, statics come in symbol-name order
//!    (rustc sorts codegen items by symbol name; v0 names carry length
//!    prefixes, so statics declared ZZ, AAA, B, A read back A B ZZ AAA).
//!    Registry order and the rendered page are identical across all 12
//!    combinations (3 profiles x 2 `use` orders x linkme/explicit).
//! 3. a) Disable, replace and add by (hook, name) work; replace keeps name,
//!    slot and priority. Bad edits (unknown target, two edits for one
//!    contribution, add under a taken name, add to an undeclared hook,
//!    missing template) are collected into one sorted startup error. A
//!    (hook, name) registered by two features is a startup error naming both
//!    features in sorted order, the same text for both registration orders.
//!    Without feature-blog, contributions to its hooks are inactive rather
//!    than errors (the bridge-without-counterpart case).
//!    b) Over tables the app lists by name, a const assertion turns the same
//!    duplicate into a compile error (E0080, "evaluation panicked: duplicate
//!    contribution ..."). A linkme slice exists only after linking, so a
//!    linkme duplicate links fine and fails at startup (`dup_linked`).
//! 4. Fragments rendered under logical names ending in `.html` escape their
//!    own variables (minijinja chooses the mode from the name), and the safe
//!    string from `hook()` is not escaped again. Measured pitfalls: returning
//!    a plain string escapes the fragment's markup a second time; a fragment
//!    named without `.html` prints `<script>` from a variable verbatim through
//!    a safe-string hook function or a plain `{% include %}` in an HTML page.
//!    `hook()` and `hook_items()` refuse a non-HTML fragment in an HTML page.
//! 5. In debug builds the loader puts a disk directory in front of the
//!    embedded templates and attaches minijinja's up-to-date checks
//!    (`TemplateSource::with_uptodate_check`, auto-reload on by default):
//!    creating, editing, breaking (the error names hook, contribution and
//!    file), fixing and deleting `related/sidebar.html` each show on the next
//!    render through the same `Environment`. Release builds attach no
//!    checks and ignore the file.
//! 6. Release, no optional minijinja features: baseline 127.5 KiB, minimal
//!    minijinja 867.0 KiB, the hooks page 1119.0 KiB (+252 KiB, +29%); with
//!    minijinja's default features 1703.0 -> 1958.5 KiB (+15%); fat LTO
//!    +236.5 KiB. linkme and explicit registration differ by under 1 KiB.
//!    Of the +210 KB of code, about 139 KB is std generics (B-tree nodes,
//!    stable sort) instantiated for hooks-core types, 26 KB unwind
//!    funclets, 24 KB hooks-core functions (Registry::build 12.6 KB) and
//!    19 KB minijinja's adapters for the two template functions.
#![forbid(unsafe_code)]

use std::fs;
use std::path::Path;
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use app::{
    APP_TEMPLATES, SIDEBAR, check, edits, error_chain, failures, keys, one_line, render, result,
    sidebar_sections,
};
use hooks_core::jinja::environment;
use hooks_core::{
    Contribution, Edits, Feature, HookDecl, Registry, RegistryError, Sources, TemplateFile,
};
use minijinja::{Environment, Error, State, Value, context};

/// The registry the app runs with: features from the linkme slices, the
/// app's templates, the app's edits.
fn linked_registry() -> Arc<Registry> {
    let sources = Sources::linked().app_templates(APP_TEMPLATES);
    match Registry::build(&sources, &edits()) {
        Ok(r) => Arc::new(r),
        Err(e) => panic!("the app's registry must build:\n{e}"),
    }
}

/// The same features registered explicitly.
fn explicit_sources() -> Sources {
    Sources::new()
        .feature(&feature_blog::FEATURE)
        .feature(&feature_comments::FEATURE)
        .feature(&feature_related::FEATURE)
        .app_templates(APP_TEMPLATES)
}

/// `href`/`src` targets under `/static/` inside `<head>`, in page order.
fn head_assets(html: &str) -> String {
    let head = html
        .split_once("<head>")
        .and_then(|(_, rest)| rest.split_once("</head>"))
        .map_or("", |(inner, _)| inner);
    head.split("\"/static/")
        .skip(1)
        .filter_map(|s| s.split_once('"').map(|(file, _)| file))
        .collect::<Vec<_>>()
        .join(",")
}

// ------------------------------------------------------------- check 1 ----

fn check1() {
    let registry = linked_registry();
    result(
        "check1.registry",
        registry.describe().trim_end().replace('\n', " | "),
    );
    let env = environment(Arc::clone(&registry), None);
    let html = match render(&env, "@blog/post.html") {
        Ok(html) => html,
        Err(e) => {
            check("check1.render", false, e);
            return;
        }
    };
    println!("RESULT check1.html:");
    for line in html.lines() {
        println!("    {line}");
    }

    let sections = sidebar_sections(&html);
    check(
        "check1.sidebar-order",
        sections == "author,newsletter,comments-compact,related,recent-comments",
        format!(
            "sidebar sections: {sections} (author 300, newsletter 200, comments = related = 100 so name decides, recent_comments 10; popular disabled)"
        ),
    );
    let head = head_assets(&html);
    check(
        "check1.head-order",
        head == "blog.css,comments.css,related.css",
        format!(
            "head assets: {head} (blog_css 100, then comments_css = related_css = 0 by name; related_js disabled)"
        ),
    );
    check(
        "check1.fragment-context",
        html.contains("Written by Ann")
            && html.contains("newsletter-sidebar")
            && html.contains("data-slot=\"blog.post.sidebar/comments\""),
        "fragments see the caller's variables (post.author), hook()'s keyword arguments (layout=\"sidebar\") and their own entry (hookable.hook/hookable.name)",
    );
    check(
        "check1.no-double-escape",
        html.contains("<section class=\"comments-compact\"")
            && html.contains("Bob: &lt;script&gt;alert(1)&lt;&#x2f;script&gt;")
            && html.contains("<title>Hello &lt;World&gt;</title>"),
        "fragment markup arrives as markup, fragment variables arrive escaped once",
    );

    match render(&env, "@blog/post_include.html") {
        Ok(included) => check(
            "check1.include-variant",
            included == html,
            if included == html {
                "a loop over hook_items() with {% include %} renders byte-identical HTML".to_owned()
            } else {
                format!("differs: {}", one_line(&included))
            },
        ),
        Err(e) => check("check1.include-variant", false, e),
    }

    check1_recursion();
}

/// A demo feature whose hooks are used by checks 1 (recursion) and 4.
static DEMO: Feature = Feature {
    name: "demo",
    hooks: &[
        HookDecl {
            feature: "demo",
            name: "demo.slot",
        },
        HookDecl {
            feature: "demo",
            name: "demo.loop",
        },
        HookDecl {
            feature: "demo",
            name: "demo.inc",
        },
    ],
    contributions: &[],
    templates: &[],
};

/// The demo hooks with one contribution per `(hook, template)` pair and the
/// given templates (registered as app templates).
fn demo_registry(
    contributions: &[(&'static str, &'static str)],
    templates: &[TemplateFile],
) -> Arc<Registry> {
    let edits = contributions
        .iter()
        .fold(Edits::new(), |edits, (hook, template)| {
            edits.add(Contribution {
                feature: "demo",
                hook,
                name: "fragment",
                priority: 0,
                template,
            })
        });
    let sources = Sources::new().feature(&DEMO).app_templates(templates);
    match Registry::build(&sources, &edits) {
        Ok(r) => Arc::new(r),
        Err(e) => panic!("demo registry: {e}"),
    }
}

fn demo_template(name: &'static str, source: &'static str) -> TemplateFile {
    TemplateFile {
        feature: "demo",
        name,
        source,
    }
}

/// A fragment that renders its own hook, three ways.
fn recursion_env() -> Environment<'static> {
    let registry = demo_registry(
        &[
            ("demo.loop", "@demo/loop.html"),
            ("demo.inc", "@demo/loop_inc.html"),
        ],
        &[
            demo_template("@demo/loop.html", "<i>{{ hook(\"demo.loop\") }}</i>"),
            demo_template(
                "@demo/loop_inc.html",
                "<i>{% for hookable in hook_items(\"demo.inc\") %}{% include hookable.template %}{% endfor %}</i>",
            ),
        ],
    );
    environment(registry, None)
}

/// A hook function without any guard: renders each fragment of the hook as
/// a separate template and returns the concatenation.
fn naive_hook(
    registry: Arc<Registry>,
    mark_safe: bool,
) -> impl Fn(&State, &str) -> Result<Value, Error> + Send + Sync + 'static {
    move |state: &State, hook: &str| {
        let mut out = String::new();
        for e in registry.entries(hook).unwrap_or(&[]) {
            let ctx = context! { text => state.lookup("text") };
            out.push_str(&state.env().get_template(e.template)?.render(ctx)?);
        }
        Ok(if mark_safe {
            Value::from_safe_string(out)
        } else {
            Value::from(out)
        })
    }
}

/// Runs in a child process (`app --recursion <mode>`), because the unguarded
/// mode is expected to overflow the stack.
fn recursion_child(mode: &str) {
    let mut env = recursion_env();
    let page = match mode {
        "guarded" => "@demo/loop.html",
        "include" => "@demo/loop_inc.html",
        "naive" => {
            let registry = demo_registry(
                &[("demo.loop", "@demo/loop.html")],
                &[demo_template(
                    "@demo/loop.html",
                    "<i>{{ hook(\"demo.loop\") }}</i>",
                )],
            );
            env.add_function("hook", naive_hook(registry, true));
            "@demo/loop.html"
        }
        other => panic!("unknown recursion mode {other}"),
    };
    match env.get_template(page).and_then(|t| t.render(())) {
        Ok(out) => println!("RECURSION rendered {} bytes", out.len()),
        Err(e) => {
            // The innermost error is the cause; the outer ones repeat the
            // same include or hook call once per level.
            let mut inner: &dyn std::error::Error = &e;
            let mut depth = 0;
            while let Some(s) = inner.source() {
                inner = s;
                depth += 1;
            }
            println!("RECURSION error after {depth} nested error(s): {inner}");
        }
    }
}

fn check1_recursion() {
    let exe = std::env::current_exe().expect("own path");
    let run = |mode: &str| {
        Command::new(&exe)
            .args(["--recursion", mode])
            .output()
            .expect("run child")
    };

    let guarded = run("guarded");
    let out = String::from_utf8_lossy(&guarded.stdout);
    check(
        "check1.recursion.guarded",
        guarded.status.success() && out.contains("hook cycle: demo.loop -> demo.loop"),
        format!("hooks-core hook(): {}", out.trim()),
    );

    let include = run("include");
    let out = String::from_utf8_lossy(&include.stdout);
    check(
        "check1.recursion.include",
        include.status.success() && out.contains("recursion limit"),
        format!("hook_items() + include: {}", out.trim()),
    );

    let naive = run("naive");
    let err = String::from_utf8_lossy(&naive.stderr);
    // 0xC00000FD is STATUS_STACK_OVERFLOW.
    let code = naive.status.code();
    check(
        "check1.recursion.unguarded-function",
        code == Some(0xC000_00FD_u32 as i32) && err.contains("has overflowed its stack"),
        format!(
            "a hook function without a guard: exit code {:#x}, stderr {:?}; minijinja's recursion limit is per render and each fragment is a new render",
            code.unwrap_or(0) as u32,
            err.trim()
        ),
    );
}

// ------------------------------------------------------------- check 3 ----

/// Stand-in for feature-dup in explicit registration. The real crate has to
/// stay unlinked in this binary, or its linkme entries would make the linked
/// registry of check 1 fail (`--bin dup_linked` shows that).
static LOCAL_DUP: Feature = Feature {
    name: "dup-local",
    hooks: &[],
    contributions: &[Contribution {
        feature: "dup-local",
        hook: SIDEBAR,
        name: "comments",
        priority: 5,
        template: "@blog/author.html",
    }],
    templates: &[],
};

fn check3() {
    let registry = match Registry::build(&explicit_sources(), &edits()) {
        Ok(r) => r,
        Err(e) => {
            check("check3.build", false, e);
            return;
        }
    };
    let mut disabled: Vec<String> = registry
        .disabled()
        .iter()
        .map(|e| format!("{}/{}", e.hook, e.name))
        .collect();
    disabled.sort();
    check(
        "check3.disable",
        disabled == ["blog.post.head/related_js", "blog.post.sidebar/popular"],
        format!("disabled by name: {disabled:?}"),
    );
    let sidebar = registry.entries(SIDEBAR).unwrap_or(&[]);
    let comments = sidebar.iter().find(|e| e.name == "comments");
    check(
        "check3.replace",
        comments.is_some_and(|e| {
            e.template == "@app/comments_compact.html"
                && e.priority == 100
                && e.feature == "comments"
                && e.replaced
        }),
        format!("{comments:?}: template swapped, name, slot and priority kept"),
    );
    let newsletter = sidebar.iter().find(|e| e.name == "newsletter");
    check(
        "check3.add",
        newsletter.is_some_and(|e| e.feature == "app" && e.priority == 200),
        format!("{newsletter:?}"),
    );
    check(
        "check3.explicit-equals-linked",
        registry.describe() == linked_registry().describe(),
        "explicit registration gives the same registry as the linkme slices",
    );

    let fwd = explicit_sources().feature(&LOCAL_DUP);
    let rev = Sources::new()
        .feature(&LOCAL_DUP)
        .feature(&feature_related::FEATURE)
        .feature(&feature_comments::FEATURE)
        .feature(&feature_blog::FEATURE)
        .app_templates(APP_TEMPLATES);
    let e_fwd = Registry::build(&fwd, &edits()).err();
    let e_rev = Registry::build(&rev, &edits()).err();
    let expected = [RegistryError::DuplicateContribution {
        hook: SIDEBAR,
        name: "comments",
        features: vec!["comments", "dup-local"],
    }];
    check(
        "check3.duplicate",
        e_fwd.as_ref().is_some_and(|e| e.0 == expected) && e_fwd == e_rev,
        format!(
            "startup error, same text for both registration orders: {}",
            e_fwd.map_or("<none>".to_owned(), |e| e.to_string())
        ),
    );

    let bad = Edits::new()
        .disable(SIDEBAR, "popularr")
        .replace(SIDEBAR, "nope", "@app/newsletter.html")
        .add(Contribution {
            feature: "app",
            hook: SIDEBAR,
            name: "comments",
            priority: 1,
            template: "@app/newsletter.html",
        })
        .add(Contribution {
            feature: "app",
            hook: "blog.post.footer",
            name: "footer_links",
            priority: 1,
            template: "@app/newsletter.html",
        })
        .disable(SIDEBAR, "related")
        .replace(SIDEBAR, "related", "@app/newsletter.html")
        .replace(SIDEBAR, "author", "@app/missing.html");
    match Registry::build(&explicit_sources(), &bad) {
        Ok(_) => check("check3.edit-errors", false, "bad edits accepted"),
        Err(errors) => {
            for e in &errors.0 {
                result("check3.edit-error", e);
            }
            let kinds: Vec<&str> = errors
                .0
                .iter()
                .map(|e| match e {
                    RegistryError::ConflictingEdits { .. } => "conflicting",
                    RegistryError::UnknownEditTarget { .. } => "unknown-target",
                    RegistryError::AddExisting { .. } => "add-existing",
                    RegistryError::AddToUnknownHook { .. } => "add-unknown-hook",
                    RegistryError::MissingTemplate { .. } => "missing-template",
                    _ => "other",
                })
                .collect();
            check(
                "check3.edit-errors",
                kinds
                    == [
                        "conflicting",
                        "unknown-target",
                        "unknown-target",
                        "add-existing",
                        "add-unknown-hook",
                        "missing-template",
                    ],
                format!("every bad edit reported in one startup error, sorted: {kinds:?}"),
            );
        }
    }

    let no_blog = Sources::new()
        .feature(&feature_comments::FEATURE)
        .feature(&feature_related::FEATURE);
    match Registry::build(&no_blog, &Edits::new()) {
        Ok(r) => {
            let mut inactive = r.inactive().to_vec();
            inactive.sort_by_key(|c| (c.hook, c.name));
            check(
                "check3.absent-hook",
                r.hook_names().count() == 0 && inactive.len() == 7,
                format!(
                    "without feature-blog the registry builds; contributions to its hooks are inactive: {}",
                    keys(&inactive)
                ),
            );
        }
        Err(e) => check("check3.absent-hook", false, e),
    }
    match Registry::build(&no_blog, &edits()) {
        Ok(_) => check("check3.absent-hook.app-edits", false, "built"),
        Err(e) => check(
            "check3.absent-hook.app-edits",
            e.0 == [RegistryError::AddToUnknownHook {
                hook: SIDEBAR,
                name: "newsletter",
            }],
            format!(
                "the app's edits without feature-blog: disable/replace of linked contributions still apply, the addition fails: {e}"
            ),
        ),
    }
}

// ------------------------------------------------------------- check 4 ----

const FRAGMENT: &str = "<p class=\"c\">{{ text }}</p>";
const XSS: &str = "<script>alert(1)</script>";
const ESCAPED: &str = "<p class=\"c\">&lt;script&gt;alert(1)&lt;&#x2f;script&gt;</p>";

/// One demo hook with one fragment registered under `fragment_name`, plus
/// pages that render it through `hook()`, `hook_items()` + include, plain
/// include, and from a `.txt` page.
fn escape_env(fragment_name: &'static str) -> (Environment<'static>, Arc<Registry>) {
    let registry = demo_registry(
        &[("demo.slot", fragment_name)],
        &[
            demo_template(fragment_name, FRAGMENT),
            demo_template("@demo/page.html", "<div>{{ hook(\"demo.slot\") }}</div>"),
            demo_template(
                "@demo/page_items.html",
                "<div>{% for hookable in hook_items(\"demo.slot\") %}{% include hookable.template %}{% endfor %}</div>",
            ),
            demo_template(
                "@demo/page_plain_include.html",
                "<div>{% include fragment %}</div>",
            ),
            demo_template("@demo/page.txt", "{{ hook(\"demo.slot\") }}"),
        ],
    );
    (environment(Arc::clone(&registry), None), registry)
}

fn render_demo(env: &Environment<'_>, page: &str, fragment_name: &str) -> Result<String, String> {
    env.get_template(page)
        .and_then(|t| t.render(context! { text => XSS, fragment => fragment_name }))
        .map_err(|e| error_chain(&e))
}

fn check4() {
    let logical = "@demo/comment.html";
    let keyed = "demo.slot/comment";

    let (env, registry) = escape_env(logical);
    let a = render_demo(&env, "@demo/page.html", logical);
    check(
        "check4.logical-name",
        a.as_deref() == Ok(&format!("<div>{ESCAPED}</div>")[..]),
        format!("fragment \"{logical}\" via hooks-core hook(): {a:?}"),
    );
    let e = render_demo(&env, "@demo/page_items.html", logical);
    check(
        "check4.logical-name.include",
        e == a,
        format!("same fragment via hook_items() + include: {e:?}"),
    );
    let h = render_demo(&env, "@demo/page.txt", logical);
    check(
        "check4.text-caller",
        h.as_deref() == Ok(ESCAPED),
        format!(
            "an .html fragment inside a .txt page escapes by its own name (allowed; the guard only rejects the unsafe direction): {h:?}"
        ),
    );

    let mut naive_env = env;
    naive_env.add_function("hook", naive_hook(Arc::clone(&registry), false));
    let b = render_demo(&naive_env, "@demo/page.html", logical);
    check(
        "check4.pitfall.plain-string",
        b.as_ref()
            .is_ok_and(|s| s.contains("&lt;p class=&quot;c&quot;&gt;&amp;lt;script")),
        format!(
            "a hook function returning a plain String: the page escapes the fragment again: {b:?}"
        ),
    );

    let (env, registry) = escape_env(keyed);
    let d = render_demo(&env, "@demo/page.html", keyed);
    check(
        "check4.guard.no-extension",
        d.as_ref().is_err_and(|e| e.contains("auto-escape None")),
        format!("fragment registered as \"{keyed}\" (no extension) is refused by hook(): {d:?}"),
    );
    let f1 = render_demo(&env, "@demo/page_items.html", keyed);
    check(
        "check4.guard.no-extension.include",
        f1.as_ref().is_err_and(|e| e.contains("auto-escape None")),
        format!("and by hook_items(): {f1:?}"),
    );
    let f2 = render_demo(&env, "@demo/page_plain_include.html", keyed);
    check(
        "check4.pitfall.plain-include",
        f2.as_ref().is_ok_and(|s| s.contains(XSS)),
        format!(
            "a plain {{% include %}} of the same template inside an .html page does not escape: {f2:?}"
        ),
    );
    let mut naive_env = env;
    naive_env.add_function("hook", naive_hook(registry, true));
    let c = render_demo(&naive_env, "@demo/page.html", keyed);
    check(
        "check4.pitfall.safe-string-no-extension",
        c.as_ref().is_ok_and(|s| s.contains(XSS)),
        format!("a hook function returning a safe string over that fragment: {c:?}"),
    );

    let txt = "@demo/comment.txt";
    let (env, _) = escape_env(txt);
    let g = render_demo(&env, "@demo/page.html", txt);
    check(
        "check4.guard.txt-fragment",
        g.as_ref().is_err_and(|e| e.contains("auto-escape None")),
        format!("a .txt fragment in an .html page is refused: {g:?}"),
    );
}

// ------------------------------------------------------------- check 5 ----

fn check5() {
    let profile = if cfg!(debug_assertions) {
        "debug"
    } else {
        "release"
    };
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("target")
        .join("check5-live")
        .join(profile);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("related")).expect("create override dir");
    let file = dir.join("related").join("sidebar.html");
    let write = |text: &str, bump: u64| {
        fs::write(&file, text).expect("write override");
        // A distinct mtime per version, independent of timestamp granularity.
        let f = fs::File::options()
            .write(true)
            .open(&file)
            .expect("open override");
        f.set_modified(SystemTime::now() + Duration::from_secs(bump))
            .expect("set mtime");
    };

    // The app's policy: the override directory is consulted in debug builds
    // only. Release builds serve the embedded templates and attach no
    // up-to-date checks.
    let disk = cfg!(debug_assertions).then(|| dir.clone());
    let env = environment(linked_registry(), disk);
    let page = || render(&env, "@blog/post.html");

    let before = page().map(|h| sidebar_sections(&h));
    write(
        "<section class=\"related-v1\">{{ post.title }}</section>",
        1,
    );
    let v1 = page();

    if cfg!(debug_assertions) {
        check(
            "check5.override-appears",
            v1.as_ref().is_ok_and(|h| {
                h.contains("<section class=\"related-v1\">Hello &lt;World&gt;</section>")
            }),
            format!(
                "before: {before:?}; after writing related/sidebar.html: {:?} (same Environment, title escaped: the override keeps the logical name)",
                v1.as_ref().map(|h| sidebar_sections(h))
            ),
        );
        write(
            "<section class=\"related-v2\">{{ post.title }}</section>",
            2,
        );
        let v2 = page().map(|h| sidebar_sections(&h));
        check(
            "check5.edit",
            v2.as_ref().is_ok_and(|s| s.contains("related-v2")),
            format!("after editing: {v2:?}"),
        );
        write("<section class=\"related-v3\">{% for %}</section>", 3);
        let broken = page();
        check(
            "check5.syntax-error",
            broken
                .as_ref()
                .is_err_and(|e| e.contains("@related/sidebar.html") && e.contains("syntax error")),
            format!("a broken override fails the render, naming the fragment: {broken:?}"),
        );
        write(
            "<section class=\"related-v3\">{{ post.title }}</section>",
            4,
        );
        let fixed = page().map(|h| sidebar_sections(&h));
        check(
            "check5.recover",
            fixed.as_ref().is_ok_and(|s| s.contains("related-v3")),
            format!("after fixing it: {fixed:?}"),
        );
        fs::remove_file(&file).expect("remove override");
        let gone = page().map(|h| sidebar_sections(&h));
        check(
            "check5.delete",
            gone == before,
            format!("after deleting it, the embedded template again: {gone:?}"),
        );
    } else {
        check(
            "check5.release-ignores-disk",
            v1.as_ref().is_ok_and(|h| {
                h.contains("<section class=\"related\">") && !h.contains("related-v1")
            }),
            format!(
                "release build: the override file exists but the embedded template renders: {:?}",
                v1.as_ref().map(|h| sidebar_sections(h))
            ),
        );
    }
    let _ = fs::remove_dir_all(&dir);
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if let [_, flag, mode] = &args[..]
        && flag == "--recursion"
    {
        recursion_child(mode);
        return;
    }
    println!(
        "template-slots app ({})",
        if cfg!(debug_assertions) {
            "debug_assertions on"
        } else {
            "debug_assertions off"
        }
    );
    check1();
    check3();
    check4();
    check5();
    println!("SUMMARY: {} failure(s)", failures());
    if failures() > 0 {
        std::process::exit(1);
    }
}
