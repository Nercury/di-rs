#!/usr/bin/env bash
# Runs everything of the final judgement from the mod author's seat and prints one line per
# finding. The full output of every step (compiler messages, program output) is kept in
# target/logs/, one file per step; the lines printed here are also in target/logs/summary.txt.
#
#   bash run.sh            everything (about two minutes after the first build)
#
# The build under test (../../attach) is only read: all build output goes to ./target. The
# script checks that at the end by comparing a checksum of its sources.
set -u
cd "$(dirname "$0")"
ATTACH=../../attach
LOGS=target/logs
mkdir -p "$LOGS"
OUT="$LOGS/summary.txt"
: > "$OUT"
EXE=""
case "$(uname -s)" in MINGW* | MSYS* | CYGWIN*) EXE=.exe ;; esac

say() { echo "$@" | tee -a "$OUT"; }
checksum() { find "$ATTACH" -path "$ATTACH/target" -prune -o -type f -print0 | sort -z | xargs -0 sha1sum | sha1sum | cut -d' ' -f1; }
BEFORE=$(checksum)

say "== toolchain: $(cargo +stable --version), $(rustc +stable --version)"

say "== 1. the two extra mods and the judge app (six registrations)"
cargo +stable build --workspace --color never > "$LOGS/build.txt" 2>&1 || say "BUILD failed, see $LOGS/build.txt"
for app in judge-app judge-plain; do
    "target/debug/$app$EXE" > "$LOGS/$app.txt" 2>&1
    status=$?
    say "JUDGE $app: exit $status, $(grep -c '^PASS' "$LOGS/$app.txt") PASS, $(grep -c '^FAIL' "$LOGS/$app.txt") FAIL"
    grep -E '^(render|by type|drop|INFO|FAIL)' "$LOGS/$app.txt" | sed 's/^/    /' | tee -a "$OUT"
done
bash count.sh | tee -a "$OUT"
say "TREE mod-autosave: $(cargo +stable tree -p mod-autosave --edges normal --prefix none --depth 1 | sed 's/ (.*//' | tr '\n' ' ')"
say "TREE mod-backup: $(cargo +stable tree -p mod-backup --edges normal --prefix none --depth 1 | sed 's/ (.*//' | tr '\n' ' ')"
say "TREE editor-core: $(cargo +stable tree -p editor-core --edges normal --prefix none | sed 's/ (.*//' | tr '\n' ' ')"

# <package> <feature>: the control form compiled with the workspace; the feature must be rejected.
rejected() {
    local package="$1" feature="$2" log="$LOGS/$1-$2.txt"
    if cargo +stable check -p "$package" --lib --features "$feature" --color never > "$log" 2>&1; then
        say "COMPILE $package/$feature: COMPILED, but was expected to be rejected"
    else
        say "COMPILE $package/$feature: rejected: $(grep -m1 -E '^error' "$log")"
    fi
}

say "== 2. mistakes the compiler stops (misuse, one feature each; full text in $LOGS/misuse-<feature>.txt)"
for feature in $(sed -n '/^\[features\]/,$p' misuse/Cargo.toml | grep -oE '^[a-z_]+'); do
    rejected misuse "$feature"
done

say "== 2. mistakes that compile (misuse/src/bin; full output in $LOGS/run-<name>.txt)"
run_bin() { # <name> [args]
    local name="$1"
    shift
    local log="$LOGS/run-$name${1:+-$1}.txt"
    "target/debug/$name$EXE" "$@" > "$log" 2>&1
    local status=$?
    local outcome
    outcome=$(grep -m1 '^OUTCOME' "$log" | sed 's/^OUTCOME //')
    if [ "$status" -ne 0 ]; then
        outcome="panic at $(grep -m1 'panicked at' "$log" | sed -E 's/.*panicked at (.*):$/\1/'): $(grep -m1 '^di:' "$log")"
    fi
    say "RUN $name${1:+ $1}: exit $status: $outcome"
}
run_bin mod_of_nothing
run_bin forgot_middle
run_bin twice_patch
run_bin twice_value
run_bin twice_value tracked
run_bin same_value_type
run_bin forgot_cx_create
run_bin field_write
run_bin orphan_hook
run_bin wrong_child_type
run_bin accidental_unit
run_bin wrong_cx
run_bin wrong_cx reorder
run_bin dependency_registration
run_bin dependency_registration both
run_bin reemit_with_lent_args
run_bin retrofit_foreign_parent

say "== 4. closure inference (inference; the shapes that compile are run as tests)"
cargo +stable test -p inference --color never > "$LOGS/inference-test.txt" 2>&1
say "INFER tests: $(grep -m1 '^test result' "$LOGS/inference-test.txt")"
say "INFER what had to be annotated in the shapes that compile:"
grep -rn 'ANNOTATION:' inference/src | sed -E 's/^([^:]+:[0-9]+):.*ANNOTATION: /    \1: /' | tee -a "$OUT"
for feature in $(sed -n '/^\[features\]/,$p' inference/Cargo.toml | grep -oE '^[a-z_]+'); do
    rejected inference "$feature"
done

say "== 5. the context argument (cx-burden)"
"target/debug/cx-burden$EXE" > "$LOGS/cx-burden.txt" 2>&1
say "CX exit $?"
sed 's/^/    /' "$LOGS/cx-burden.txt" | tee -a "$OUT"
rejected cx-burden bound_as_child
# How often the context is written in the code of the three roles.
count_cx() { # <label> <files..>
    local label="$1"
    shift
    local passed ignored named
    # A context passed on: `(cx` or `cx,` or `cx)` outside closure headers and signatures.
    passed=$(cat "$@" | grep -vE '^\s*//' | grep -oE '\((cx|[a-z_.]+\.cx\(\))[,)]' | wc -l)
    # A hook or constructor that ignores its context: a closure that starts with `|_,`.
    ignored=$(cat "$@" | grep -vE '^\s*//' | grep -oE '\|_,' | wc -l)
    # A hook or constructor that names it: a closure that starts with `|cx,`.
    named=$(cat "$@" | grep -vE '^\s*//' | grep -oE '\|cx,' | wc -l)
    say "CXCOUNT $label: passed on at $passed call sites; closures that ignore it $ignored, that name it $named"
}
count_cx "core (WindowOps and open_window)" "$ATTACH/core/src/lib.rs"
count_cx "the scenario's four mods" "$ATTACH"/mod-*/src/lib.rs
count_cx "the two extra mods" mod-autosave/src/lib.rs mod-backup/src/lib.rs
count_cx "the judge app" judge-app/src/main.rs

AFTER=$(checksum)
if [ "$BEFORE" = "$AFTER" ]; then
    say "== the sources of the build under test are unchanged ($AFTER)"
else
    say "== THE BUILD UNDER TEST CHANGED while this ran: $BEFORE -> $AFTER"
fi
