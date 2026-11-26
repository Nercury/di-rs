//! The app's build script is a direct dependent of feature-blog (links =
//! "blog"), so it receives DEP_BLOG_* (check 5). It uses DEP_BLOG_ASKAMA to
//! let an askama template in this crate extend a template that lives in
//! feature-blog without knowing where that crate sits on disk (check 4).

use std::fmt::Write as _;
use std::path::PathBuf;
use std::{env, fs};

fn main() {
    let mut dep_vars: Vec<String> = env::vars()
        .map(|(k, _)| k)
        .filter(|k| k.starts_with("DEP_"))
        .collect();
    dep_vars.sort();
    println!("cargo::rustc-env=APP_BUILD_DEP_VARS={}", dep_vars.join(","));
    let blog_templates = env::var("DEP_BLOG_TEMPLATES").unwrap_or_default();
    println!("cargo::rustc-env=APP_BUILD_SAW_DEP_BLOG_TEMPLATES={blog_templates}");

    // askama reads its config and templates in the proc macro, relative to
    // CARGO_MANIFEST_DIR, from string literals only. A literal cannot name a
    // registry crate's directory, so generate the derive here: the config file
    // lists the blog's absolute askama dir, and the derive names the config by
    // absolute path (askama joins it onto the manifest dir, which keeps an
    // absolute path as is).
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    let blog_askama = env::var("DEP_BLOG_ASKAMA").expect("feature-blog publishes DEP_BLOG_ASKAMA");
    let config = out.join("askama-generated.toml");
    // TOML literal strings ('...') keep Windows backslashes as they are.
    fs::write(&config, format!("[general]\ndirs = ['{blog_askama}']\n")).unwrap();

    let mut code = String::new();
    writeln!(code, "#[derive(askama::Template)]").unwrap();
    writeln!(
        code,
        "#[template(source = {source:?}, ext = \"html\", config = {config:?})]",
        source = "{% extends \"post.html\" %}{% block title %}[via DEP_BLOG_ASKAMA] {{ title }}{% endblock %}",
        config = config.display().to_string(),
    )
    .unwrap();
    writeln!(
        code,
        "pub struct ExtendsBlogViaMetadata<'a> {{ pub title: &'a str, pub body: &'a str }}"
    )
    .unwrap();
    fs::write(out.join("askama_generated.rs"), code).unwrap();

    println!("cargo::rerun-if-changed=build.rs");
}
