#!/usr/bin/env bash
# Re-runs every probe of this review against the crate at the repository root. Everything is
# built into ./target, and what the probes print is kept in ./target/logs.
#
# Usage, from anywhere: research/attach-judging/crate-review/run.sh
#
# What is here:
#   newcomer/       a base crate, a stateful mod, a mod that nests a parent, a mod of that
#                   parent from a third crate, and an app that shares the registry between two
#                   threads three ways; written from README.md, the crate docs and
#                   examples/editor.rs alone
#   wrong_turns/    one example per wrong turn of a newcomer or question of the API review;
#                   examples named ok_* have to run, the others have to be rejected
#   claims/         the guarantees, the "not checked" statements and the roles section of the
#                   crate docs as tests; the stack, allocation and time statements as programs
#   fixtures_on.py  the crate's must-not-compile fixtures on another toolchain than the
#                   declared one
set -u
cd "$(dirname "$0")"
crate="../../.."
logs="target/logs"
mkdir -p "$logs"

step() { printf '\n== %s\n' "$1"; }

step "newcomer app (three ways to share one registry between two threads)"
cargo +stable run -q -p newcomer_app

step "wrong turns on stable (compiler output in $logs/wrong_turns-stable)"
./wrong_turns.sh stable

step "docs against behaviour: tests"
cargo +stable test -q -p claims 2>&1 | grep -E "^test result|FAILED|panicked"

step "docs against behaviour: allocations (Costs)"
cargo +stable run -q --release -p claims --bin allocs

step "docs against behaviour: stack (Builder::max_depth, How deep a scope owns)"
cargo +stable run -q --release -p claims --bin stack
cargo +stable run -q -p claims --bin stack

step "docs against behaviour: times, roughly (Costs)"
cargo +stable run -q --release -p claims --bin timing

step "packaging: what would ship"
(cd "$crate" && cargo +stable package --list --allow-dirty) > "$logs/package-list.txt" 2>&1
echo "$(wc -l < "$logs/package-list.txt") files, of which outside src, tests, examples and the root:"
grep -c -E '^(\.idea|plans|reference|research)/' "$logs/package-list.txt"

step "packaging: public items without docs or Debug"
(cd "$crate" && cargo +stable rustc --lib --target-dir research/attach-judging/crate-review/target/crate-lints -- \
    -W missing_docs -W missing_debug_implementations) 2>&1 | grep -E "^warning|-->"

step "rust-version: 1.98.1 with and without the check"
(cd "$crate" && cargo +1.98.1 check --target-dir research/attach-judging/crate-review/target/crate-1.98.1) 2>&1 | tail -n 3
(cd "$crate" && cargo +1.98.1 test --ignore-rust-version --no-fail-fast \
    --target-dir research/attach-judging/crate-review/target/crate-1.98.1) 2>&1 | grep -E "^test result"

step "the crate's must-not-compile fixtures on 1.98.1, version gate off"
python fixtures_on.py 1.98.1 | tail -n 1
