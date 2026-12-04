#!/usr/bin/env bash
# The machine code of the crate beside that of the research build, function by function.
#
#   bash code.sh        the transcript is target/logs/code.txt
#
# Two comparisons, both by tools/asmdiff.py on the assembly rustc writes with --emit=asm:
#
# 1. calls:   ./code/crate and ./code/research make the same calls (code/paths.rs: create,
#             emit, emit_mut, child, child_mut, child_count, into_parent, drop), one against
#             the crate and one against research/attach/di, each compiled as one codegen unit.
# 2. harness: the two adapters of the timing harness as campaign.ps1 builds them (default
#             release profile): ./harness against the crate, ../final-audit/harness against
#             the research build. This is the code whose times compare.py puts side by side.
#
# Everything is built from clean into ./target/code. Nothing else is written.
set -u
cd "$(dirname "$0")"
LOGS=target/logs
mkdir -p "$LOGS"
OUT="$LOGS/code.txt"
: > "$OUT"
say() { echo "$@" | tee -a "$OUT"; }
asm() { find "$1" -name '*.s' | sort; }

rm -rf target/code
say "== $(rustc +stable --version)"
say "== 1. the calls of code/paths.rs, one codegen unit"
RUSTFLAGS="--emit=asm -C codegen-units=1" cargo +stable build --release --manifest-path code/crate/Cargo.toml --target-dir target/code/calls-crate 2>&1 | tail -1
RUSTFLAGS="--emit=asm -C codegen-units=1" cargo +stable build --release --manifest-path code/research/Cargo.toml --target-dir target/code/calls-research 2>&1 | tail -1
# shellcheck disable=SC2046
python tools/asmdiff.py $(asm target/code/calls-research) -- $(asm target/code/calls-crate) | tee -a "$OUT" > /dev/null
sed -n '/^== 1\./,$p' "$OUT" | sed -n '2,3p;/everything that is not/,$p'

say "== 2. the adapters of the timing harness, as they are measured"
RUSTFLAGS="--emit=asm" cargo +stable build --release -p audit-crate --target-dir target/code/harness-crate 2>&1 | tail -1
RUSTFLAGS="--emit=asm" cargo +stable build --release --locked --manifest-path ../final-audit/Cargo.toml -p audit-attach --target-dir target/code/harness-research 2>&1 | tail -1
# shellcheck disable=SC2046
python tools/asmdiff.py $(asm target/code/harness-research) -- $(asm target/code/harness-crate) > "$LOGS/code-harness.txt"
cat "$LOGS/code-harness.txt" >> "$OUT"
sed -n '1,2p;/everything that is not/,$p' "$LOGS/code-harness.txt"
