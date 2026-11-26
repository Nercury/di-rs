//! Records which links metadata reaches a build script whose package depends
//! on feature-blog only transitively (through feature-theme).

fn main() {
    let get = |k: &str| std::env::var(k).unwrap_or_default();
    println!(
        "cargo::rustc-env=PROBE_DEP_BLOG_TEMPLATES={}",
        get("DEP_BLOG_TEMPLATES")
    );
    println!(
        "cargo::rustc-env=PROBE_DEP_THEME_BLOG_TEMPLATES={}",
        get("DEP_THEME_BLOG_TEMPLATES")
    );
    let mut seen: Vec<String> = std::env::vars()
        .map(|(k, _)| k)
        .filter(|k| k.starts_with("DEP_"))
        .collect();
    seen.sort();
    println!("cargo::rustc-env=PROBE_DEP_VARS={}", seen.join(","));
    println!("cargo::rerun-if-changed=build.rs");
}
