#!/usr/bin/env bash
# The probes and fixtures of this directory, in both profiles; the transcript is
# target/logs/probes.txt. The build under test (../../attach) is only read.
set -u
cd "$(dirname "$0")"
LOGS=target/logs
mkdir -p "$LOGS"
OUT="$LOGS/probes.txt"
: > "$OUT"
EXE=""
case "$(uname -s)" in MINGW* | MSYS* | CYGWIN*) EXE=.exe ;; esac
say() { echo "$@" | tee -a "$OUT"; }
run() {
    say "\$ $*"
    "$@" 2>&1 | tee -a "$OUT"
    say "  -> exit ${PIPESTATUS[0]}"
}

say "== toolchain: $(cargo +stable --version), $(rustc +stable --version)"
for profile in debug release; do
    flag=""
    [ "$profile" = release ] && flag="--release"
    say "== probes, $profile"
    cargo +stable build $flag -p confirm-probes 2>&1 | tail -1 | tee -a "$OUT"
    run "target/$profile/confirm$EXE"
    run "target/$profile/stack_limit$EXE"
done

say "== fixtures: the control forms compile; each feature is the form under test"
if cargo +stable check -p confirm-fixtures --color never > "$LOGS/fixture-control.txt" 2>&1; then
    say "FIXTURE control: compiles ($(grep -c '^warning' "$LOGS/fixture-control.txt") warnings)"
else
    say "FIXTURE control: DOES NOT COMPILE (see $LOGS/fixture-control.txt)"
fi
check() { # <feature> <text the compiler is expected to print if the check under test fires>
    local feature="$1" wanted="$2" log="$LOGS/fixture-$1.txt"
    if cargo +stable check -p confirm-fixtures --features "$feature" --color never > "$log" 2>&1; then
        say "FIXTURE $feature: COMPILES ($(grep -c '^warning' "$log") warnings)"
    elif grep -q -- "$wanted" "$log"; then
        say "FIXTURE $feature: rejected with the expected text: $(grep -m1 '^error' "$log")"
    else
        say "FIXTURE $feature: rejected, but without \`$wanted\`: $(grep -m1 '^error' "$log")"
    fi
    grep -E '^(error|warning: unused)|= note: |= help: ' "$log" | grep -v 'could not compile' | sed 's/^/    | /' | tee -a "$OUT"
}
check emit_wrong_kind 'emit it with `emit_mut`'
check bare_hook_wrong_kind 'register its hooks with `on_mut`'
check not_an_event 'is not a shared event'
check stray_semicolon_option 'that must be used'
check stray_semicolon_box 'that must be used'
check stray_semicolon_plain_child 'that must be used'
check discarded_create 'that must be used'
say "== done"
