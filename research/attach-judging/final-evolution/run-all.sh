#!/usr/bin/env bash
# Runs every evolution probe and writes target/logs/summary.txt (also printed).
#
#   bash run-all.sh              patches, tests, must-not-compile fixtures, the unchanged scenario
#                                against di-islands (5 to 10 minutes from a clean target)
#   bash run-all.sh --timings    the same, then one pass of timings.sh (8 more minutes; the timing
#                                programs pin themselves, but they need a machine that does nothing
#                                else: see timings.sh for taking several passes)
#
# Needs cargo +stable 1.100 and python 3. Nothing outside target/ is written.
S="$(cd "$(dirname "$0")" && pwd)"
cd "$S" || exit 1
LOGS=target/logs
mkdir -p "$LOGS"
OUT="$LOGS/summary.txt"
: > "$OUT"
say() { echo "$@" | tee -a "$OUT"; }

# ---- the patches --------------------------------------------------------------------------------
say "== PATCHES: lines of each copy against the file it was copied from (code = not blank, not a comment)"
DI=../../attach/di/src/lib.rs
python tools/diffstat.py --split EVO-ASYNC-HOOKS --split EVO-NESTED \
    $DI islands/di/src/lib.rs $DI sendable/di/src/lib.rs $DI modes/di/src/lib.rs \
    $DI fallible/di/src/lib.rs $DI keys/di/src/lib.rs $DI deps/di/src/lib.rs \
    ../evolution/space/src/lib.rs space-undo/src/lib.rs | tee -a "$OUT"
say "== PATCHES to the scenario crates"
pairs=()
for crate in core mod-theme mod-logger mod-statusbar mod-clock; do
    pairs+=("../../attach/$crate/src/lib.rs" "fallible/scenario-generic/$crate/src/lib.rs")
done
for crate in core mod-theme mod-logger mod-statusbar mod-clock; do
    pairs+=("../../attach/$crate/src/lib.rs" "fallible/scenario-trait/$crate/src/lib.rs")
done
pairs+=(../../attach/core/src/lib.rs islands/scenario-sync/core/src/lib.rs)
pairs+=(../../attach/mod-theme/src/lib.rs keys/keyed-mod-theme/src/lib.rs)
python tools/diffstat.py "${pairs[@]}" | tee -a "$OUT"

# ---- the tests ----------------------------------------------------------------------------------
say "== TESTS: cargo +stable test --workspace"
cargo +stable test --workspace -- --nocapture --test-threads=1 > "$LOGS/tests.txt" 2>&1
say "exit $?; $(grep -E '^test result' "$LOGS/tests.txt" | awk '{passed += $4; failed += $6} END {print passed " passed, " failed " failed"}')"
# The unchanged behaviour tests of the build under test, per copy.
for copy in modes fallible keys deps; do
    cargo +stable test -p "di-$copy" > "$LOGS/di-$copy.txt" 2>&1
    say "di-$copy against the build's own tests: $(grep -E '^test result' "$LOGS/di-$copy.txt" | awk '{printf "%s passed/%s failed; ", $4, $6}')"
done
for copy in islands sendable; do
    cargo +stable test -p "di-$copy" > "$LOGS/di-$copy.txt" 2>&1
    say "di-$copy (unit tests and doctest only): $(grep -E '^test result' "$LOGS/di-$copy.txt" | awk '{printf "%s passed/%s failed; ", $4, $6}')"
done
# What the probes print about themselves.
grep -E '^(test [a-z0-9_]+ \.\.\. )?(J|S|I|M|F|H|R|O|K|N|D)[0-9]+ (attach|islands|modes|fallible|registrar|keys)' "$LOGS/tests.txt" \
    | sed -E 's/^test [a-z0-9_]+ \.\.\. //' >> "$OUT"

# ---- uses that must not compile -----------------------------------------------------------------
say "== FIXTURES: cargo +stable check -p evo-fixtures [--features <one>]"
cargo +stable check -p evo-fixtures > "$LOGS/fixtures-control.txt" 2>&1
say "control (no feature): exit $?"
expect() { # feature, expected error code or text
    local log="$LOGS/fixture-$1.txt"
    cargo +stable check -p evo-fixtures --features "$1" > "$log" 2>&1
    local code=$? first verdict=UNEXPECTED
    first="$(grep -m1 -E '^error' "$log")"
    if [ $code -ne 0 ] && grep -qE "^error(\[$2\])?: .*" "$log" && echo "$first" | grep -qF "$2"; then verdict=rejected; fi
    say "$verdict $1: $first"
}
expect step1_registry_shared E0277
expect step1_registry_static E0277
expect step1_borrowed_parent E0521
expect islands_rc_capture_ctor E0277
expect islands_rc_capture_hook E0277
expect islands_scope_leaves E0277
expect islands_worker_from_cx E0521
expect sendable_rc_child E0277
expect sendable_scope_shared_without_lock E0277
expect modes_generic_mod E0277
expect modes_unchanged_mod_in_islands E0308
expect modes_unchanged_core_in_islands E0308
expect modes_rc_capture_in_islands E0277
expect modes_rc_child_in_sendable E0277
expect modes_blanket_registrar E0277
expect fallible_app_old_mods E0308
expect fallible_app_old_core E0308
expect fallible_create_in_generic_mod E0599
expect fallible_emit_async_holds_scope E0502
expect fallible_async_hook_through_sync_event "lifetime may not live long enough"
expect registrar_wrong_parent_hook E0271
expect registrar_handle_trait_not_imported E0599
expect registrar_create_in_portable_mod E0271

# ---- the unchanged scenario and the build's own tests against di-islands ------------------------
say "== ISLANDS, UNCHANGED: research/attach's crates and behaviour tests against di-islands (islands/scenario)"
for package in editor-core mod-theme mod-logger mod-statusbar mod-clock; do
    log="$LOGS/islands-unchanged-$package.txt"
    (cd islands/scenario && cargo +stable check -p "$package" --target-dir ../../target/islands-scenario) > "$log" 2>&1
    say "$package: exit $?; $(grep -m1 -E '^error' "$log")"
done
log="$LOGS/islands-unchanged-di-tests.txt"
(cd islands/scenario && cargo +stable check -p di-tests --tests --target-dir ../../target/islands-scenario) > "$log" 2>&1
say "di-tests (behaviour.rs): exit $?; $(grep -cE '^error\[E0277\]' "$log") errors E0277 at $(awk '/^error\[E0277\]/ {want = 1; next} want && /-->/ {print $2; want = 0}' "$log" | sort -u | wc -l) registrations that capture an Rc"

# ---- carried over: an async closure and a Send boxed future (design-independent) ----------------
say "== ASYNC + SEND (../evolution/single/async_send.rs, rustc +stable): can an async mod be erased into a Send future?"
mkdir -p target/single
for cfg in closure boxed by_trait; do
    rustc +stable --edition 2024 --cfg $cfg ../evolution/single/async_send.rs -o target/single/async_send_$cfg.exe         > "$LOGS/async-send-$cfg.txt" 2>&1
    say "--cfg $cfg: exit $?; $(grep -m1 -E '^error' "$LOGS/async-send-$cfg.txt")"
done

# ---- timings ------------------------------------------------------------------------------------
if [ "$1" = "--timings" ]; then
    say "== TIMINGS (release): one pass of timings.sh; for numbers to keep, run several passes on a quiet machine"
    bash timings.sh 1 | tee -a "$OUT"
    python tools/tabulate.py "$(ls -t "$LOGS"/timings-*.txt | head -1)" | tee -a "$OUT"
fi

echo
echo "summary: $S/$OUT"
