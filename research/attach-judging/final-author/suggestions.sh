#!/usr/bin/env bash
# Checks the small changes to di that this judgement suggests, on a scratch copy of the build
# under test below target/scratch (the build itself is only read):
#
# 1. `#[diagnostic::on_unimplemented]` on `Event` and `EventMut`, so that `on` for an exclusive
#    event (and `on_mut` for a shared one) says which method to use instead.
# 2. A duplicate-registration message that says so when both call sites are the same place,
#    which is what a registration function that ran twice produces.
# 3. A mod registered for `Scope<X>` rejected at registration: nothing creates a scope of a
#    scope, so such a mod never runs, and `X` was meant. The check goes by the type's name,
#    which is a heuristic: `type_name` promises no format.
# 4. A report, before the lock, of values that are attached plain although their type has mods
#    of its own (the mod that forgot `cx.create`). A report and not a panic, because a type may
#    be attached plain in one place and created through the registry in another on purpose.
#
#   bash suggestions.sh     prints the messages before and after; logs in target/logs/
set -eu
cd "$(dirname "$0")"
LOGS=target/logs
SCRATCH=target/scratch
mkdir -p "$LOGS"
rm -rf "$SCRATCH"
mkdir -p "$SCRATCH/probe/src/bin"
for crate in di core mod-logger mod-statusbar mod-clock; do
    cp -r "../../attach/$crate" "$SCRATCH/$crate"
done

cat > "$SCRATCH/Cargo.toml" << 'EOF'
[workspace]
members = ["di", "core", "mod-logger", "mod-statusbar", "mod-clock", "probe"]
resolver = "3"

[workspace.package]
version = "0.1.0"
edition = "2024"
rust-version = "1.100"
publish = false
EOF
cat > "$SCRATCH/probe/Cargo.toml" << 'EOF'
[package]
name = "probe"
version.workspace = true
edition.workspace = true
publish.workspace = true

[features]
wrong_event_kind = []

[dependencies]
di = { path = "../di" }
editor-core = { path = "../core" }
mod-logger = { path = "../mod-logger" }
mod-statusbar = { path = "../mod-statusbar" }
mod-clock = { path = "../mod-clock" }
EOF
cp misuse/src/wrong_event_kind.rs "$SCRATCH/probe/src/wrong_event_kind.rs"
cat > "$SCRATCH/probe/src/lib.rs" << 'EOF'
#![allow(dead_code)]
mod wrong_event_kind;
EOF
cat > "$SCRATCH/probe/src/bin/twice.rs" << 'EOF'
fn main() {
    let mut builder = di::Builder::new();
    mod_logger::register(&mut builder, None);
    mod_logger::register(&mut builder, None);
}
EOF
cat > "$SCRATCH/probe/src/bin/scope_parent.rs" << 'EOF'
struct Panel {
    title: String,
}

fn main() {
    let mut builder = di::Builder::new();
    builder.attach(|_, panel: &mut di::Scope<Panel>| panel.title.push('!'));
    println!("accepted: the mod of `Scope<Panel>` is registered and will never run");
}
EOF

show() { # <label>: the three messages with the scratch copy as it is now
    (cd "$SCRATCH" && cargo +stable check -p probe --lib --features wrong_event_kind --color never) > "$LOGS/suggest-kind-$1.txt" 2>&1 || true
    echo "--- $1: \`on\` for an exclusive event"
    grep -E '^(error|\s+= (note|help)|\s+\|\s+-*\s*\^)' "$LOGS/suggest-kind-$1.txt" | grep -vE 'could not compile|aborting' | sed 's/^/    /'
    (cd "$SCRATCH" && cargo +stable run -q -p probe --bin twice --color never) > "$LOGS/suggest-twice-$1.txt" 2>&1 || true
    echo "--- $1: a registration function that ran twice"
    grep -E '^di:' "$LOGS/suggest-twice-$1.txt" | sed 's/^/    /'
    (cd "$SCRATCH" && cargo +stable run -q -p probe --bin scope_parent --color never) > "$LOGS/suggest-scope-$1.txt" 2>&1 || true
    echo "--- $1: a mod of \`Scope<Panel>\`"
    grep -E '^(di:|accepted|thread)' "$LOGS/suggest-scope-$1.txt" | sed 's/^/    /'
}

show before

python - "$SCRATCH/di/src/lib.rs" << 'EOF'
import sys
path = sys.argv[1]
source = open(path, encoding="utf-8").read()

def once(old, new):
    global source
    assert source.count(old) == 1, old
    source = source.replace(old, new)

# 1. Say which method takes the other kind of event.
once(
    "pub trait Event: 'static {",
    """#[diagnostic::on_unimplemented(
    message = "`{Self}` is not a shared event",
    label = "`on` and `emit` take an event that implements `di::Event`",
    note = "if `{Self}` implements `di::EventMut`, it is an exclusive event: register the hook with `on_mut`, emit with `emit_mut`"
)]
pub trait Event: 'static {""",
)
once(
    "pub trait EventMut: 'static {",
    """#[diagnostic::on_unimplemented(
    message = "`{Self}` is not an exclusive event",
    label = "`on_mut` and `emit_mut` take an event that implements `di::EventMut`",
    note = "if `{Self}` implements `di::Event`, it is a shared event: register the hook with `on`, emit with `emit`"
)]
pub trait EventMut: 'static {""",
)
# 2. The same place twice is a registration function that ran twice.
once(
    """    panic!(
        "di: `{child}` is already attached to `{parent}`: first at {first}, again at {again}; \\
         a parent type has one child of a type"
    )""",
    """    if first == again {
        panic!(
            "di: `{child}` is already attached to `{parent}` by this same call, at {first}; \\
             the registration function around it ran twice"
        )
    }
    panic!(
        "di: `{child}` is already attached to `{parent}`: first at {first}, again at {again}; \\
         a parent type has one child of a type"
    )""",
)
# 3. A mod of a scope never runs.
once(
    """    fn push_mod<P: 'static>(&mut self, child: Option<(TypeId, &'static str)>, run: Mod<P>) -> Option<u32> {
""",
    """    fn push_mod<P: 'static>(&mut self, child: Option<(TypeId, &'static str)>, run: Mod<P>) -> Option<u32> {
        if type_name::<P>().starts_with(concat!(module_path!(), "::Scope<")) {
            panic!(
                "di: a mod of `{}` would never run: a mod is registered for the parent type itself, \\
                 the type that is handed to `Cx::create`, not for its scope",
                type_name::<P>()
            )
        }
""",
)
# 4. Report the children that are attached plain although their type has mods.
once(
    """    max_depth: u32,
}

impl Builder {""",
    """    max_depth: u32,
    /// Every child that is attached as it is: the id of the table its own mods would be in,
    /// its type, the parent type and the place.
    plain_children: Vec<(TypeId, &'static str, &'static str, &'static Location<'static>)>,
}

impl Builder {""",
)
once(
    "Builder { tables: Tables::default(), attached: HashMap::new(), max_depth: 64 }",
    "Builder { tables: Tables::default(), attached: HashMap::new(), max_depth: 64, plain_children: Vec::new() }",
)
once(
    """        let slot = self.push_mod(child, run);
""",
    """        let slot = self.push_mod(child, run);
        if child.is_some() {
            self.plain_children.push((TypeId::of::<Mods<C>>(), type_name::<C>(), type_name::<P>(), Location::caller()));
        }
""",
)
once(
    """    /// Ends the registration phase. The registry cannot change""",
    """    /// Registrations that are probably mistakes, to be read before [`Builder::build`]: a child
    /// whose type has mods of its own although it is attached as a plain value, so that those
    /// mods never run on it.
    pub fn suspects(&self) -> Vec<String> {
        let has_mods = |(mods, ..): &&(TypeId, &str, &str, &Location<'_>)| self.tables.contains_key(mods);
        let describe = |(_, child, parent, at): &(TypeId, &str, &str, &Location<'_>)| {
            format!(
                "`{child}` is attached to `{parent}` as a plain value at {at}, but `{child}` has mods of its \\
                 own: they run only on a `{child}` that is created through `Cx::create`"
            )
        };
        self.plain_children.iter().filter(has_mods).map(describe).collect()
    }

    /// Ends the registration phase. The registry cannot change""",
)
open(path, "w", encoding="utf-8", newline="\n").write(source)
EOF

show after

cat > "$SCRATCH/probe/src/bin/plain_child.rs" << 'EOF'
use editor_core::{Render, Window};
use mod_statusbar::StatusBar;

fn main() {
    let mut builder = di::Builder::new();
    // A status bar mod that forgot `cx.create`, next to the clock, which is a mod of `StatusBar`.
    builder
        .attach(|_, _: &mut Window| StatusBar::new(None))
        .on::<Render>(|_, _, bar, render| bar.render_into(render.out));
    mod_clock::register(&mut builder, None);
    // Attached plain and without mods of its own: not reported.
    mod_logger::register(&mut builder, None);
    for suspect in builder.suspects() {
        println!("suspect: {suspect}");
    }
}
EOF
(cd "$SCRATCH" && cargo +stable run -q -p probe --bin plain_child --color never) > "$LOGS/suggest-plain-after.txt" 2>&1 || true
echo "--- after: a status bar attached without \`cx.create\` while the clock mods \`StatusBar\`"
sed 's/^/    /' "$LOGS/suggest-plain-after.txt"

# The tests of di on the changed copy. One of them asserts the old wording for the same place
# (`first and again are the same place`), so it is expected to fail and would change with it.
(cd "$SCRATCH" && cargo +stable test -q -p di --color never) > "$LOGS/suggest-di-tests.txt" 2>&1 || true
echo "--- the tests of di on the changed copy:"
grep -E '^test result|--- FAILED|same place' "$LOGS/suggest-di-tests.txt" | sed 's/^/    /'
