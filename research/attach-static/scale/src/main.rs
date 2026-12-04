//! Compile time and code size of the static design as the number of mods grows.
//!
//! Run: `cargo +stable run --release -p scale`. Arguments choose other sizes (multiples of 4):
//! `-- 128 256` shows where release builds become slow and takes over ten minutes; `--keep` reuses
//! projects generated earlier.
//!
//! For each size (4, 16, 64 mods by default) and shape the program generates three projects under
//! `target/scale/` and builds them with the cargo that runs it:
//!
//! - `static`: a `mods` library (parent types, one hook trait, the mods, one registration function
//!   per mod) and an `app` that folds every registration into a `di::Registry`, creates the root
//!   parent, calls the `tick` hook three times and prints the rendering.
//! - `declared`: the same on `variants/declared`, where the app declares the parent types with a
//!   macro and no index parameters exist.
//! - `plain`: the same behaviour written by hand, one struct per parent with one field per child
//!   and direct calls. It uses the mods' value types and functions, so the difference to `static`
//!   is the composition only.
//!
//! Shapes: `flat` puts every mod on one parent (one slot, a list of N mods). `nested` uses N/4
//! parent types in a chain: each has three mods of its own and one mod that creates the next
//! parent through the registry (N/4 slots, scopes nested N/4 deep).
//!
//! Times are for the `app` crate alone: its source is rewritten before each timed build, so the
//! dependencies stay compiled. Each time is the fastest of `REPEATS` runs of `cargo check`,
//! `cargo build` and `cargo build --release`, and includes cargo's own start-up and, for the
//! builds, linking; `plain` is the floor that shows how much of it that is. `text_bytes` is the
//! size of the release executable's `.text` section. When a build exceeds the default
//! `recursion_limit` of 128, the app is generated again with a higher one, which the line reports.
//! The three apps of one shape and size must print the same line.

#![forbid(unsafe_code)]

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

const REPEATS: usize = 5;

#[derive(Clone, Copy, PartialEq)]
enum Design {
    Static,
    Declared,
    Plain,
}

impl Design {
    fn name(self) -> &'static str {
        match self {
            Design::Static => "static",
            Design::Declared => "declared",
            Design::Plain => "plain",
        }
    }
}

#[derive(Clone, Copy)]
enum Kind {
    /// Changes the parent, attaches nothing.
    Patch,
    /// Attaches a counter that hooks `tick` and `render`.
    Counter,
    /// Creates the parent with this index through the registry and attaches its scope.
    Nest(usize),
}

/// The mods of one parent type, as (global mod number, kind), in registration order.
type Parents = Vec<Vec<(usize, Kind)>>;

fn flat(mods: usize) -> Parents {
    vec![(0..mods).map(|i| (i, if i % 4 == 0 { Kind::Patch } else { Kind::Counter })).collect()]
}

fn nested(mods: usize) -> Parents {
    let parents = mods / 4;
    (0..parents)
        .map(|parent| {
            let first = parent * 4;
            let last = if parent + 1 < parents { Kind::Nest(parent + 1) } else { Kind::Counter };
            vec![(first, Kind::Counter), (first + 1, Kind::Patch), (first + 2, Kind::Counter), (first + 3, last)]
        })
        .collect()
}

/// `mods/src/lib.rs`: everything except the composition. `di` is the crate name of the library.
fn mods_source(parents: &Parents, design: Design) -> String {
    let mut s = String::from("#![forbid(unsafe_code)]\n#![allow(unused_imports)]\n\nuse std::fmt::Write;\n\n");
    let declared = design == Design::Declared;
    if design != Design::Plain {
        s += "use di::{Attach, Create, Mod, Scope};\n\n";
    }
    for parent in 0..parents.len() {
        writeln!(s, "pub struct P{parent} {{\n    pub value: u64,\n}}\n").unwrap();
    }
    s += "pub trait Hooks<P> {\n    fn tick(&mut self, _parent: &mut P) {}\n    fn render(&self, _parent: &P, _out: &mut String) {}\n}\n\n\
          impl<P> Hooks<P> for () {}\n\n\
          impl<P, Last: Hooks<P>, Earlier: Hooks<P>> Hooks<P> for (Last, Earlier) {\n    \
          fn tick(&mut self, parent: &mut P) {\n        self.1.tick(parent);\n        self.0.tick(parent);\n    }\n    \
          fn render(&self, parent: &P, out: &mut String) {\n        self.1.render(parent, out);\n        self.0.render(parent, out);\n    }\n}\n\n";
    if design == Design::Static {
        s += "pub fn register_root() -> di::Parent<P0> {\n    di::parent()\n}\n\n";
    }
    for (parent, mods) in parents.iter().enumerate() {
        for &(i, kind) in mods {
            match kind {
                Kind::Patch => {
                    writeln!(
                        s,
                        "pub fn patch{i}(parent: &mut P{parent}) {{\n    parent.value = parent.value.wrapping_mul(31).wrapping_add({i});\n}}\n"
                    )
                    .unwrap();
                    if design != Design::Plain {
                        writeln!(
                            s,
                            "pub struct Patch{i};\n\n\
                             impl<C> Mod<P{parent}, C> for Patch{i} {{\n    type Child = ();\n    \
                             fn attach(&self, parent: &mut P{parent}, _cx: &C) {{\n        patch{i}(parent)\n    }}\n}}\n\n\
                             pub fn register{i}() -> Attach<P{parent}, Patch{i}> {{\n    di::attach(Patch{i})\n}}\n"
                        )
                        .unwrap();
                    }
                }
                Kind::Counter => {
                    writeln!(
                        s,
                        "pub struct Counter{i} {{\n    pub count: u32,\n}}\n\n\
                         impl Counter{i} {{\n    \
                         pub fn new(parent: &mut P{parent}) -> Self {{\n        parent.value = parent.value.wrapping_add({i});\n        Counter{i} {{ count: 0 }}\n    }}\n    \
                         pub fn tick(&mut self, parent: &mut P{parent}) {{\n        self.count += 1;\n        parent.value = parent.value.rotate_left(1) ^ {i};\n    }}\n    \
                         pub fn render(&self, out: &mut String) {{\n        let _ = write!(out, \" m{i}={{}}\", self.count);\n    }}\n}}\n"
                    )
                    .unwrap();
                    if design != Design::Plain {
                        writeln!(
                            s,
                            "pub struct Count{i};\n\n\
                             impl<C> Mod<P{parent}, C> for Count{i} {{\n    type Child = Counter{i};\n    \
                             fn attach(&self, parent: &mut P{parent}, _cx: &C) -> Counter{i} {{\n        Counter{i}::new(parent)\n    }}\n}}\n\n\
                             impl Hooks<P{parent}> for Counter{i} {{\n    \
                             fn tick(&mut self, parent: &mut P{parent}) {{\n        Counter{i}::tick(self, parent)\n    }}\n    \
                             fn render(&self, _parent: &P{parent}, out: &mut String) {{\n        Counter{i}::render(self, out)\n    }}\n}}\n\n\
                             pub fn register{i}() -> Attach<P{parent}, Count{i}> {{\n    di::attach(Count{i})\n}}\n"
                        )
                        .unwrap();
                    }
                }
                Kind::Nest(child) => {
                    writeln!(
                        s,
                        "pub fn seed{i}(parent: &P{parent}) -> P{child} {{\n    P{child} {{ value: parent.value.wrapping_add(1) }}\n}}\n\n\
                         pub fn open{i}(out: &mut String, child: &P{child}) {{\n    let _ = write!(out, \" [p{child}={{}}\", child.value);\n}}\n"
                    )
                    .unwrap();
                    if design != Design::Plain {
                        // The index parameter `I` exists only in the design with inferred slots.
                        let (params, bound, index) = if declared {
                            ("C", format!("Create<P{child}>"), "")
                        } else {
                            ("C, I", format!("Create<P{child}, I>"), ", I")
                        };
                        let registration = if declared {
                            format!(
                                "pub fn register{i}() -> Attach<P{parent}, Nest{i}> {{\n    di::attach(Nest{i})\n}}\n"
                            )
                        } else {
                            format!(
                                "pub fn register{i}() -> (di::Parent<P{child}>, Attach<P{parent}, Nest{i}>) {{\n    (di::parent(), di::attach(Nest{i}))\n}}\n"
                            )
                        };
                        writeln!(
                            s,
                            "pub struct Nest{i};\n\npub struct Nested{i}<K>(pub Scope<P{child}, K>);\n\n\
                             impl<{params}> Mod<P{parent}, C{index}> for Nest{i}\nwhere\n    C: {bound},\n{{\n    type Child = Nested{i}<C::Children>;\n    \
                             fn attach(&self, parent: &mut P{parent}, cx: &C) -> Self::Child {{\n        Nested{i}(cx.create(seed{i}(parent)))\n    }}\n}}\n\n\
                             impl<K: Hooks<P{child}>> Hooks<P{parent}> for Nested{i}<K> {{\n    \
                             fn tick(&mut self, _parent: &mut P{parent}) {{\n        let (child, children) = self.0.parts_mut();\n        children.tick(child);\n    }}\n    \
                             fn render(&self, _parent: &P{parent}, out: &mut String) {{\n        let (child, children) = self.0.parts();\n        open{i}(out, child);\n        children.render(child, out);\n        out.push(']');\n    }}\n}}\n\n\
                             {registration}"
                        )
                        .unwrap();
                    }
                }
            }
        }
    }
    s
}

/// `app/src/main.rs` for the two designs that compose through a registry.
fn registry_app(parents: &Parents, design: Design, recursion_limit: Option<u32>) -> String {
    let mut s = String::new();
    if let Some(limit) = recursion_limit {
        writeln!(s, "#![recursion_limit = \"{limit}\"]").unwrap();
    }
    s += "#![forbid(unsafe_code)]\n\nuse di::Create;\nuse mods::*;\n\n";
    if design == Design::Declared {
        s += "di::registry! {\n    struct App {\n";
        for parent in 0..parents.len() {
            writeln!(s, "        p{parent}: P{parent},").unwrap();
        }
        s += "    }\n}\n\n";
    }
    s += "fn main() {\n";
    s += if design == Design::Declared {
        "    let registry = App::new()"
    } else {
        "    let registry = di::Registry::new()\n        .with(register_root())"
    };
    for mods in parents {
        for &(i, _) in mods {
            write!(s, "\n        .with(register{i}())").unwrap();
        }
    }
    s += ";\n    let mut scope = registry.create(P0 { value: std::hint::black_box(1) });\n    \
          for _ in 0..std::hint::black_box(3u32) {\n        let (parent, children) = scope.parts_mut();\n        children.tick(parent);\n    }\n    \
          let mut out = String::new();\n    let (parent, children) = scope.parts();\n    children.render(parent, &mut out);\n    \
          println!(\"p0={}{out}\", parent.value);\n}\n";
    s
}

/// `app/src/main.rs` written by hand: one struct per parent, direct calls.
fn plain_app(parents: &Parents) -> String {
    let mut s = String::from("#![forbid(unsafe_code)]\n\nuse mods::*;\n\n");
    for (parent, mods) in parents.iter().enumerate() {
        writeln!(s, "struct Plain{parent} {{").unwrap();
        // Fields in reverse construction order, the parent last: the drop order of a scope.
        for &(i, kind) in mods.iter().rev() {
            match kind {
                Kind::Patch => {}
                Kind::Counter => writeln!(s, "    c{i}: Counter{i},").unwrap(),
                Kind::Nest(child) => writeln!(s, "    n{i}: Plain{child},").unwrap(),
            }
        }
        writeln!(
            s,
            "    parent: P{parent},\n}}\n\nimpl Plain{parent} {{\n    fn new(mut parent: P{parent}) -> Self {{"
        )
        .unwrap();
        for &(i, kind) in mods {
            match kind {
                Kind::Patch => writeln!(s, "        patch{i}(&mut parent);").unwrap(),
                Kind::Counter => writeln!(s, "        let c{i} = Counter{i}::new(&mut parent);").unwrap(),
                Kind::Nest(child) => writeln!(s, "        let n{i} = Plain{child}::new(seed{i}(&parent));").unwrap(),
            }
        }
        write!(s, "        Plain{parent} {{ ").unwrap();
        for &(i, kind) in mods.iter().rev() {
            match kind {
                Kind::Patch => {}
                Kind::Counter => write!(s, "c{i}, ").unwrap(),
                Kind::Nest(_) => write!(s, "n{i}, ").unwrap(),
            }
        }
        s += "parent }\n    }\n\n    fn tick(&mut self) {\n";
        for &(i, kind) in mods {
            match kind {
                Kind::Patch => {}
                Kind::Counter => writeln!(s, "        self.c{i}.tick(&mut self.parent);").unwrap(),
                Kind::Nest(_) => writeln!(s, "        self.n{i}.tick();").unwrap(),
            }
        }
        s += "    }\n\n    fn render(&self, out: &mut String) {\n";
        for &(i, kind) in mods {
            match kind {
                Kind::Patch => {}
                Kind::Counter => writeln!(s, "        self.c{i}.render(out);").unwrap(),
                Kind::Nest(_) => writeln!(
                    s,
                    "        open{i}(out, &self.n{i}.parent);\n        self.n{i}.render(out);\n        out.push(']');"
                )
                .unwrap(),
            }
        }
        s += "    }\n}\n\n";
    }
    s += "fn main() {\n    let mut plain = Plain0::new(P0 { value: std::hint::black_box(1) });\n    \
          for _ in 0..std::hint::black_box(3u32) {\n        plain.tick();\n    }\n    \
          let mut out = String::new();\n    plain.render(&mut out);\n    println!(\"p0={}{out}\", plain.parent.value);\n}\n";
    s
}

/// The cargo that runs this program, so that the generated projects are built by the toolchain of
/// `cargo +<toolchain> run -p scale`. Started directly, the program would fall back to whatever
/// `cargo` is the default, so it refuses.
fn outer_cargo() -> std::ffi::OsString {
    std::env::var_os("CARGO").unwrap_or_else(|| {
        eprintln!("run this through cargo: cargo +stable run --release -p scale");
        std::process::exit(2);
    })
}

/// Size of the `.text` section of a Windows executable: the machine code, without the padding to
/// file alignment that hides small differences in the file size.
fn text_bytes(exe: &Path) -> Option<u32> {
    let bytes = std::fs::read(exe).ok()?;
    let u16_at = |at: usize| Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?) as usize);
    let u32_at = |at: usize| Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?));
    let pe = u32_at(0x3c)? as usize;
    if bytes.get(pe..pe + 4)? != [b'P', b'E', 0, 0] {
        return None;
    }
    let sections = u16_at(pe + 6)?;
    let table = pe + 24 + u16_at(pe + 20)?;
    (0..sections).find_map(|index| {
        let header = table + index * 40;
        (bytes.get(header..header + 8)? == [b'.', b't', b'e', b'x', b't', 0, 0, 0]).then(|| u32_at(header + 8))?
    })
}

fn workspace() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().expect("the package is inside the workspace")
}

fn toml_path(path: &Path) -> String {
    path.display().to_string().replace('\\', "/")
}

struct Project {
    dir: PathBuf,
    app_source: String,
}

impl Project {
    fn generate(design: Design, shape: &str, mods: usize, parents: &Parents, recursion_limit: Option<u32>) -> Project {
        let dir = workspace().join("target").join("scale").join(format!("{}-{shape}-{mods}", design.name()));
        let library = match design {
            Design::Static => Some(workspace().join("di")),
            Design::Declared => Some(workspace().join("variants").join("declared")),
            Design::Plain => None,
        };
        let dependency = match &library {
            Some(path) => {
                let package = if design == Design::Declared { ", package = \"di-declared\"" } else { "" };
                format!("di = {{ path = \"{}\"{package} }}\n", toml_path(path))
            }
            None => String::new(),
        };
        let manifest = |name: &str, dependencies: &str| {
            format!(
                "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n[dependencies]\n{dependencies}"
            )
        };
        let write = |relative: &str, content: &str| {
            let path = dir.join(relative);
            std::fs::create_dir_all(path.parent().unwrap()).expect("create the project directory");
            // Unchanged files keep their modification time, so `--keep` runs do not rebuild `mods`.
            if std::fs::read_to_string(&path).ok().as_deref() != Some(content) {
                std::fs::write(&path, content).expect("write a generated file");
            }
        };
        write("Cargo.toml", "[workspace]\nmembers = [\"mods\", \"app\"]\nresolver = \"3\"\n");
        write("mods/Cargo.toml", &manifest("mods", &dependency));
        write("mods/src/lib.rs", &mods_source(parents, design));
        write("app/Cargo.toml", &manifest("app", &format!("{dependency}mods = {{ path = \"../mods\" }}\n")));
        let app_source = match design {
            Design::Plain => plain_app(parents),
            _ => registry_app(parents, design, recursion_limit),
        };
        write("app/src/main.rs", &app_source);
        Project { dir, app_source }
    }

    fn cargo(&self, args: &[&str]) -> (bool, String, f64) {
        let mut command = Command::new(outer_cargo());
        command.current_dir(&self.dir).args(args).args(["--quiet", "--offline", "--color", "never", "-p", "app"]);
        let start = Instant::now();
        let output = command.output().expect("run cargo");
        let seconds = start.elapsed().as_secs_f64();
        (output.status.success(), String::from_utf8_lossy(&output.stderr).into_owned(), seconds)
    }

    /// The fastest of `REPEATS` builds of the app crate alone.
    fn time(&self, args: &[&str]) -> Result<f64, String> {
        let (ok, errors, _) = self.cargo(args);
        if !ok {
            return Err(errors);
        }
        let mut best = f64::MAX;
        for repeat in 0..REPEATS {
            let touched = format!("{}// build {repeat} of {args:?}\n", self.app_source);
            std::fs::write(self.dir.join("app/src/main.rs"), touched).expect("rewrite the app source");
            let (ok, errors, seconds) = self.cargo(args);
            if !ok {
                return Err(errors);
            }
            best = best.min(seconds);
        }
        Ok(best)
    }

    fn release_exe(&self) -> PathBuf {
        self.dir.join("target").join("release").join(format!("app{}", std::env::consts::EXE_SUFFIX))
    }
}

struct Measured {
    check: f64,
    debug: f64,
    release: f64,
    exe_bytes: u64,
    text_bytes: Option<u32>,
    stdout: String,
    recursion_limit: Option<u32>,
}

fn measure(design: Design, shape: &str, mods: usize, parents: &Parents) -> Result<Measured, String> {
    // The default recursion limit is tried first; the limit that was needed is reported.
    let mut errors = String::new();
    for recursion_limit in [None, Some(256), Some(512), Some(1024)] {
        let project = Project::generate(design, shape, mods, parents, recursion_limit);
        let check = match project.time(&["check"]) {
            Ok(seconds) => seconds,
            Err(output) if output.contains("recursion_limit") => {
                errors = output;
                continue;
            }
            Err(output) => return Err(output),
        };
        let debug = project.time(&["build"])?;
        let release = project.time(&["build", "--release"])?;
        let exe = project.release_exe();
        let exe_bytes = std::fs::metadata(&exe).map_err(|e| format!("{}: {e}", exe.display()))?.len();
        let run = Command::new(&exe).output().map_err(|e| format!("{}: {e}", exe.display()))?;
        let stdout = String::from_utf8_lossy(&run.stdout).trim().to_string();
        let text_bytes = text_bytes(&exe);
        return Ok(Measured { check, debug, release, exe_bytes, text_bytes, stdout, recursion_limit });
    }
    Err(errors)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut sizes: Vec<usize> = args.iter().filter_map(|arg| arg.parse().ok()).collect();
    if sizes.is_empty() {
        sizes = vec![4, 16, 64];
    }
    if !args.iter().any(|arg| arg == "--keep") {
        let _ = std::fs::remove_dir_all(workspace().join("target").join("scale"));
    }

    let version = Command::new(outer_cargo()).arg("--version").output().expect("run cargo");
    println!("toolchain: {}", String::from_utf8_lossy(&version.stdout).trim());

    let mut failures = 0;
    for &mods in &sizes {
        for (shape, parents) in [("flat", flat(mods)), ("nested", nested(mods))] {
            let mut outputs = Vec::new();
            for design in [Design::Static, Design::Declared, Design::Plain] {
                match measure(design, shape, mods, &parents) {
                    Ok(m) => {
                        let limit = m.recursion_limit.map_or("default".to_string(), |limit| limit.to_string());
                        let text = m.text_bytes.map_or("n/a".to_string(), |bytes| bytes.to_string());
                        println!(
                            "RESULT scale design={} shape={shape} mods={mods} parents={} check_s={:.2} debug_s={:.2} release_s={:.2} exe_bytes={} text_bytes={text} recursion_limit={limit}",
                            design.name(),
                            parents.len(),
                            m.check,
                            m.debug,
                            m.release,
                            m.exe_bytes
                        );
                        outputs.push(m.stdout);
                    }
                    Err(errors) => {
                        failures += 1;
                        println!("FAIL scale design={} shape={shape} mods={mods}: the build failed", design.name());
                        for line in errors.lines().take(40) {
                            println!("     | {line}");
                        }
                    }
                }
            }
            let same = outputs.len() == 3 && outputs.iter().all(|out| !out.is_empty() && *out == outputs[0]);
            if same {
                let shown: String = outputs[0].chars().take(72).collect();
                println!(
                    "PASS scale-output shape={shape} mods={mods}: the three apps print the same line ({shown}...)"
                );
            } else {
                failures += 1;
                println!("FAIL scale-output shape={shape} mods={mods}: outputs differ: {outputs:?}");
            }
        }
    }
    if failures > 0 {
        std::process::exit(1);
    }
}
