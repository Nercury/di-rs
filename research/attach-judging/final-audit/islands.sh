#!/usr/bin/env bash
# Scratch check: "islands" (single-threaded scopes on several threads, one locked registry).
# Copies the di crate of the build under test to target/islands/lib.rs, adds `Send + Sync` to
# what the registry stores, and runs islands/tests/islands.rs against the copy. Prints the diff.
set -eu
cd "$(dirname "$0")"
SRC=../../attach/di/src/lib.rs
OUT=target/islands
mkdir -p "$OUT"
sed -E \
    -e 's|^type Mod<P> = Box<dyn Fn\(Cx<'"'"'_>, &mut P\) -> Link>;|type Mod<P> = Box<dyn Fn(Cx<'"'"'_>, \&mut P) -> Link + Send + Sync>;|' \
    -e 's|^(type SharedCall<E> = dyn Fn\(.*\));$|\1 + Send + Sync;|' \
    -e 's|^(type ExclusiveCall<E> = dyn Fn\(.*\));$|\1 + Send + Sync;|' \
    -e 's|^type Tables = HashMap<TypeId, Box<dyn Any>,|type Tables = HashMap<TypeId, Box<dyn Any + Send + Sync>,|' \
    -e 's|F: Fn\(Cx<'"'"'_>, &mut P\) -> C \+ '"'"'static,|F: Fn(Cx<'"'"'_>, \&mut P) -> C + Send + Sync + '"'"'static,|' \
    -e 's|(hook: impl Fn\(.*\)) \+ '"'"'static\)|\1 + Send + Sync + '"'"'static)|' \
    -e 's|fn table_mut<T: Default \+ '"'"'static>|fn table_mut<T: Default + Send + Sync + '"'"'static>|' \
    -e 's|^#\[cfg\(test\)\]$|#[cfg(any())]|' \
    "$SRC" > "$OUT/lib.rs"
echo "== what was changed in the copy of di (diff against the build under test):"
diff "$SRC" "$OUT/lib.rs" | grep '^[<>]' || true
echo "== lines changed: $(diff "$SRC" "$OUT/lib.rs" | grep -c '^>')"
cargo +stable test --manifest-path islands/Cargo.toml --target-dir target/islands-build 2>&1 | grep -E "^test |test result|error" || true
