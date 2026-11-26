//! App-side build-script helper for route (b). Each feature's build script publishes one
//! descriptor through `links` + `cargo::metadata=di_descriptor=..`; Cargo hands it to the
//! build script of every package that depends on the feature directly, as the environment
//! variable `DEP_<LINKS>_DI_DESCRIPTOR`. This helper collects those variables, validates the
//! graph they describe and writes `$OUT_DIR/wiring.rs` with a `Services` struct and a `wire()`
//! function that constructs every service in dependency order.
//!
//! Descriptor format: `feature:<package>;path:<crate path>;ty:<type>;ctor:<fn>;
//! provides:<Contract,..>;requires:<Contract,..>;bridge:<yes|no>`, several joined by `|` when
//! an intermediate package re-publishes the descriptors of its own dependencies.
//!
//! Validation (each a build error reported through `cargo::error`): two features providing
//! the same contract, a non-bridge feature requiring a contract nobody provides, and a
//! dependency cycle. A bridge (`bridge:yes`) is wired when all of its requirements are
//! provided and skipped otherwise; a skipped bridge is never named, so it is not linked.
//!
//! The generated code passes each requirement as `&dyn b_contracts::<Contract>` and assigns
//! each provider to `&dyn b_contracts::<Contract>`, so rustc rejects a descriptor that does not
//! match the code.
//!
//! [`generate_from`] runs the same validation and generation on descriptors from another
//! source (the hybrid route's c-wiring reads them from `[package.metadata.di]`).
#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fmt::Write as _;
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

const SUFFIX: &str = "_DI_DESCRIPTOR";

/// One feature's service: what the generated code constructs and what it needs.
#[derive(Debug, Clone)]
pub struct Descriptor {
    /// Where the descriptor came from: the links name as in `DEP_<LINKS>_*`, or `metadata`.
    pub source: String,
    /// Package name, for messages and the generated variable name.
    pub feature: String,
    /// Crate path as the app can name it (`b_log`, `b_pack_republish::b_cache`).
    pub path: String,
    pub ty: String,
    pub ctor: String,
    pub provides: Vec<String>,
    pub requires: Vec<String>,
    pub bridge: bool,
}

struct Plan {
    /// Indices into the descriptor list, in construction order.
    order: Vec<usize>,
    /// Contract name -> index of the providing descriptor.
    provider: BTreeMap<String, usize>,
    /// (feature, reason) for bridges left out.
    skipped: Vec<(String, String)>,
}

/// Microseconds since the Unix epoch, for the build-script ordering measurement.
pub fn now_micros() -> u128 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_micros()).unwrap_or(0)
}

pub fn generate() {
    let started = now_micros();
    println!("cargo::rerun-if-changed=build.rs");
    // Measurement scaffolding: the runner reads this from cargo's JSON messages.
    println!("cargo::rustc-env=DI_BUILD_SCRIPT_STARTED_US={started}");

    let mut dep_keys: Vec<String> = env::vars().map(|(k, _)| k).filter(|k| k.starts_with("DEP_")).collect();
    dep_keys.sort();
    let mut vars: Vec<(String, String)> =
        env::vars().filter(|(k, _)| k.starts_with("DEP_") && k.ends_with(SUFFIX)).collect();
    vars.sort();

    let mut errors = Vec::new();
    let mut descriptors = Vec::new();
    for (key, value) in &vars {
        let links = &key["DEP_".len()..key.len() - SUFFIX.len()];
        for text in value.split('|').filter(|t| !t.is_empty()) {
            match parse(links, text) {
                Ok(d) => descriptors.push(d),
                Err(e) => errors.push(e),
            }
        }
    }
    emit(&descriptors, errors, &dep_keys);
}

/// Validates descriptors from any source and writes `$OUT_DIR/wiring.rs`, or reports every
/// problem through `cargo::error`.
pub fn generate_from(descriptors: &[Descriptor]) {
    emit(descriptors, Vec::new(), &[]);
}

fn emit(descriptors: &[Descriptor], mut errors: Vec<String>, dep_keys: &[String]) {
    let plan = match plan(descriptors) {
        Ok(plan) => Some(plan),
        Err(mut e) => {
            errors.append(&mut e);
            None
        }
    };
    if let (true, Some(plan)) = (errors.is_empty(), plan) {
        let out_dir = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR is set for build scripts"));
        fs::write(out_dir.join("wiring.rs"), render(descriptors, &plan, dep_keys)).expect("write wiring.rs");
    } else {
        for e in &errors {
            println!("cargo::error={e}");
        }
    }
}

fn parse(links: &str, text: &str) -> Result<Descriptor, String> {
    let mut fields = BTreeMap::new();
    for part in text.split(';').filter(|p| !p.is_empty()) {
        let (k, v) = part.split_once(':').ok_or_else(|| format!("DEP_{links}{SUFFIX}: `{part}` is not `key:value`"))?;
        fields.insert(k.trim().to_owned(), v.trim().to_owned());
    }
    let get = |k: &str| fields.get(k).cloned().ok_or_else(|| format!("DEP_{links}{SUFFIX}: missing `{k}`"));
    let list = |k: &str| -> Vec<String> {
        fields.get(k).map(|v| v.split(',').filter(|s| !s.is_empty()).map(str::to_owned).collect()).unwrap_or_default()
    };
    Ok(Descriptor {
        source: links.to_owned(),
        feature: get("feature")?,
        path: get("path")?,
        ty: get("ty")?,
        ctor: get("ctor")?,
        provides: list("provides"),
        requires: list("requires"),
        bridge: fields.get("bridge").map(String::as_str) == Some("yes"),
    })
}

fn plan(ds: &[Descriptor]) -> Result<Plan, Vec<String>> {
    let mut errors = Vec::new();
    let mut provider: BTreeMap<String, usize> = BTreeMap::new();
    let add_provider = |provider: &mut BTreeMap<String, usize>, errors: &mut Vec<String>, i: usize| {
        for c in &ds[i].provides {
            match provider.get(c) {
                Some(&j) => errors.push(format!(
                    "contract `{c}` is provided by both `{}` and `{}`; exactly one direct dependency may provide it",
                    ds[j].feature, ds[i].feature
                )),
                None => {
                    provider.insert(c.clone(), i);
                }
            }
        }
    };
    let mut wired: BTreeSet<usize> = BTreeSet::new();
    for (i, _) in ds.iter().enumerate().filter(|(_, d)| !d.bridge) {
        add_provider(&mut provider, &mut errors, i);
        wired.insert(i);
    }
    for d in ds.iter().filter(|d| !d.bridge) {
        for r in d.requires.iter().filter(|r| !provider.contains_key(*r)) {
            errors.push(format!("`{}` requires `{r}`, which no direct dependency provides", d.feature));
        }
    }
    // Bridges join once everything they bridge is present (repeat: a bridge may need another).
    loop {
        let ready: Vec<usize> = ds
            .iter()
            .enumerate()
            .filter(|(i, d)| d.bridge && !wired.contains(i) && d.requires.iter().all(|r| provider.contains_key(r)))
            .map(|(i, _)| i)
            .collect();
        if ready.is_empty() {
            break;
        }
        for i in ready {
            add_provider(&mut provider, &mut errors, i);
            wired.insert(i);
        }
    }
    let skipped = ds
        .iter()
        .enumerate()
        .filter(|(i, d)| d.bridge && !wired.contains(i))
        .map(|(_, d)| {
            let missing: Vec<&str> =
                d.requires.iter().filter(|r| !provider.contains_key(*r)).map(String::as_str).collect();
            (d.feature.clone(), format!("bridge: {} not provided", missing.join(", ")))
        })
        .collect();
    if !errors.is_empty() {
        return Err(errors);
    }

    let deps_of = |i: usize| -> BTreeSet<usize> { ds[i].requires.iter().map(|r| provider[r]).collect() };
    let mut order = Vec::new();
    let mut done = BTreeSet::new();
    loop {
        let ready: Vec<usize> = wired
            .iter()
            .copied()
            .filter(|i| !done.contains(i) && deps_of(*i).iter().all(|j| done.contains(j)))
            .collect();
        if ready.is_empty() {
            break;
        }
        for i in ready {
            order.push(i);
            done.insert(i);
        }
    }
    if order.len() < wired.len() {
        let stuck: Vec<String> = wired
            .iter()
            .filter(|i| !done.contains(i))
            .map(|&i| {
                let needs: Vec<String> =
                    ds[i].requires.iter().map(|r| format!("{r} from `{}`", ds[provider[r]].feature)).collect();
                format!("`{}` needs {}", ds[i].feature, needs.join(", "))
            })
            .collect();
        return Err(vec![format!("dependency cycle: {}", stuck.join("; "))]);
    }
    Ok(Plan { order, provider, skipped })
}

fn render(ds: &[Descriptor], plan: &Plan, dep_keys: &[String]) -> String {
    let var = |i: usize| ds[i].feature.replace('-', "_");
    let mut out =
        String::from("// Generated by b-wiring from feature descriptors (DESCRIPTORS lists each one's source).\n");
    out.push_str("#[allow(dead_code)]\npub struct Services {\n");
    for &i in &plan.order {
        let _ = writeln!(out, "    pub {}: {}::{},", var(i), ds[i].path, ds[i].ty);
    }
    out.push_str("}\n\npub fn wire() -> Services {\n");
    for &i in &plan.order {
        let d = &ds[i];
        let args: Vec<String> = d.requires.iter().map(|r| format!("&{}", var(plan.provider[r]))).collect();
        let _ = writeln!(out, "    let {} = {}::{}::{}({});", var(i), d.path, d.ty, d.ctor, args.join(", "));
        for c in &d.provides {
            let _ = writeln!(out, "    let _: &dyn b_contracts::{c} = &{};", var(i));
        }
    }
    let fields: Vec<String> = plan.order.iter().map(|&i| var(i)).collect();
    let _ = writeln!(out, "    Services {{ {} }}\n}}\n", fields.join(", "));
    let wired: Vec<String> = plan.order.iter().map(|&i| format!("{:?}", ds[i].feature)).collect();
    let _ = writeln!(out, "/// Features in construction order.\npub const WIRED: &[&str] = &[{}];", wired.join(", "));
    let skipped: Vec<String> = plan.skipped.iter().map(|(f, why)| format!("({f:?}, {why:?})")).collect();
    let _ = writeln!(
        out,
        "/// Bridges left out: (feature, reason).\npub const SKIPPED: &[(&str, &str)] = &[{}];",
        skipped.join(", ")
    );
    let seen: Vec<String> = ds.iter().map(|d| format!("({:?}, {:?})", d.source, d.feature)).collect();
    let _ = writeln!(
        out,
        "/// Descriptors read: (source: links name as in DEP_<LINKS>_*, or `metadata`; feature).\npub const DESCRIPTORS: &[(&str, &str)] = &[{}];",
        seen.join(", ")
    );
    let keys: Vec<String> = dep_keys.iter().map(|k| format!("{k:?}")).collect();
    let _ = writeln!(
        out,
        "/// Every DEP_* variable the build script received.\npub const DEP_KEYS_SEEN: &[&str] = &[{}];",
        keys.join(", ")
    );
    out
}
