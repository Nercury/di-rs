#!/usr/bin/env bash
# Tries the one change this confirmation suggests on a scratch copy of the build's di crate:
# the duplicate report of `Builder::attach` told apart by the constructor instead of by the
# call site (suggestion/patch.py says why). The copy lives below target/scratch; the build under
# test is only read.
#
#   bash suggestion.sh     copies, patches, runs the build's own tests of di against the copy
#                          and the four tests of suggestion/duplicates.rs
set -u
cd "$(dirname "$0")"
HERE="$(pwd)"
SCRATCH="$HERE/target/scratch/di"
LOGS="$HERE/target/logs"
mkdir -p "$LOGS"
rm -rf "$SCRATCH"
mkdir -p "$SCRATCH"
cp -r ../../attach/di/src ../../attach/di/tests "$SCRATCH/"
cp ../../attach/rustfmt.toml "$SCRATCH/"
# A package and a workspace of its own: the copy takes nothing from the build's workspace.
cat > "$SCRATCH/Cargo.toml" << 'MANIFEST'
[workspace]

[package]
name = "di"
version = "0.1.0"
edition = "2024"
rust-version = "1.100"
publish = false
MANIFEST
before=$(grep -vcE '^\s*(//.*)?$' "$SCRATCH/src/lib.rs")
python suggestion/patch.py "$SCRATCH/src/lib.rs" || exit 1
after=$(grep -vcE '^\s*(//.*)?$' "$SCRATCH/src/lib.rs")
echo "SUGGESTION code lines of lib.rs: $before -> $after"
cp suggestion/duplicates.rs "$SCRATCH/tests/"
(cd "$SCRATCH" && cargo +stable fmt -- --check) > "$LOGS/suggestion-fmt.txt" 2>&1
echo "SUGGESTION rustfmt --check on the patched copy: exit $?"
(cd "$SCRATCH" && cargo +stable clippy --all-targets -- -D warnings) > "$LOGS/suggestion-clippy.txt" 2>&1
echo "SUGGESTION clippy -D warnings on the patched copy: exit $?"
(cd "$SCRATCH" && cargo +stable test) > "$LOGS/suggestion-test.txt" 2>&1
echo "SUGGESTION cargo test on the patched copy: exit $?"
grep -E '^(     Running|test result)' "$LOGS/suggestion-test.txt" | sed -E 's/\(.*\)//' | paste - - | sed 's/^/    /'
grep -E '^test .* FAILED|panicked at' "$LOGS/suggestion-test.txt" | sed 's/^/    /'
