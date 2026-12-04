#!/usr/bin/env bash
# Runs every probe of the evolution judge and writes logs/summary.txt.
# Usage: bash run-all.sh   (from any directory; needs cargo +stable 1.100)
S="$(cd "$(dirname "$0")" && pwd)"
OUT="$S/logs/summary.txt"
mkdir -p "$S/logs"
: > "$OUT"

t() { # dir, package, test target
  local log="$S/logs/$(basename "$1")-$2-$3.txt"
  (cd "$S/$1" && cargo +stable test -p "$2" --test "$3" -- --nocapture --test-threads=1) > "$log" 2>&1
  echo "TEST $1 -p $2 --test $3: $(grep -E '^test result' "$log" | head -1)" >> "$OUT"
  grep -E '^(J[0-9]|S[0-9]|F[0-9]|O[0-9]|MODES|RIDER|CONTEND)' "$log" >> "$OUT"
}

f() { # dir, package, bin, extra cargo args..., expects a compile error
  local dir="$1" pkg="$2" bin="$3"; shift 3
  local log="$S/logs/$(basename "$dir")-fail-$bin$(echo "$*" | tr -c 'a-z0-9' '_').txt"
  (cd "$S/$dir" && cargo +stable check -p "$pkg" --bin "$bin" "$@") > "$log" 2>&1
  local code=$?
  echo "CHECK $dir -p $pkg --bin $bin $*: exit $code; first error: $(grep -m1 -E '^error' "$log")" >> "$OUT"
}

# several parents: two mods + an index of live instances + a pair cell
t attach-lean-erased evo join
t attach-components evo join
t attach-embedded-slot evo join
t attach-static evo join
f attach-embedded-slot evo-fail typed_join
f attach-static evo-fail typed_join
f attach-static evo-fail typed_join --features control
t attach-embedded-slot evo rider
# several parents: arena + pair table (crate `space`)
t attach-lean-erased evo space_join
t attach-components evo space_join
t attach-embedded-slot evo space_join
t attach-static evo space_join

# threads
(cd "$S/attach-lean-erased" && cargo +stable test -p sketch-threads) > "$S/logs/lean-sketch-threads.txt" 2>&1
echo "TEST attach-lean-erased -p sketch-threads (builder's): $(grep -E '^test result' "$S/logs/lean-sketch-threads.txt" | head -1)" >> "$OUT"
t attach-lean-erased evo-threads modes
f attach-lean-erased evo-fail generic_attach
f attach-lean-erased evo-fail rc_logger_shared
t attach-components evo modes
t attach-embedded-slot evo modes
t attach-static evo threads
f attach-static evo-fail scenario_registry_sync
f attach-static evo-fail scenario_registry_sync --features control

# fallible and async constructors
t lean-try evo fallible_async
f lean-try evo-fail fallible_app_old_mods
t comp-try evo fallible
t slot-try evo fallible_async
t static-try evo fallible_async
f static-try evo-fail fallible_under_plain
f static-try evo-fail fallible_under_plain --features second

# override
t lean-ovr evo override_mod
t comp-ovr evo override_mod
t slot-ovr evo override_mod
t static-ovr evo override_mod
f static-ovr evo-fail remove_twice_registered

# corners
f attach-embedded-slot evo-fail parent_traits
(cd "$S/attach-static" && cargo +stable check -p fixtures --bin cycle_erased --no-default-features) > "$S/logs/static-cycle-erased.txt" 2>&1
echo "CHECK attach-static fixtures cycle_erased (builder's fixture): first error: $(grep -m1 -E '^error' "$S/logs/static-cycle-erased.txt")" >> "$OUT"
for cfg in closure boxed by_trait; do
  (cd "$S/single" && rustc +stable --edition 2024 --cfg $cfg async_send.rs -o out/async_send_$cfg.exe) > "$S/logs/single-async-send-$cfg.txt" 2>&1
  echo "RUSTC single/async_send.rs --cfg $cfg: exit $?; $(grep -m1 -E '^error' "$S/logs/single-async-send-$cfg.txt")" >> "$OUT"
done
(cd "$S/single" && rustc +stable --edition 2024 --crate-type lib overlap.rs --out-dir out) > "$S/logs/single-overlap.txt" 2>&1
echo "RUSTC single/overlap.rs: exit $?; $(grep -m1 -E '^error' "$S/logs/single-overlap.txt")" >> "$OUT"
(cd "$S/single" && rustc +stable --edition 2024 -A unexpected_cfgs borrowed_events.rs -o out/borrowed_events.exe && ./out/borrowed_events.exe) > "$S/logs/single-borrowed-events.txt" 2>&1
echo "RUSTC+RUN single/borrowed_events.rs: exit $?; $(tail -1 "$S/logs/single-borrowed-events.txt")" >> "$OUT"

cat "$OUT"
(cd "$S/single" && rustc +stable --edition 2024 registrar.rs -o out/registrar.exe && ./out/registrar.exe) > "$S/logs/single-registrar.txt" 2>&1
echo "RUSTC+RUN single/registrar.rs: exit $?; $(tail -1 "$S/logs/single-registrar.txt")" >> "$OUT"
cat "$OUT" | tail -2
