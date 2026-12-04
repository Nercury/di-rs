#!/usr/bin/env bash
# The must-not-compile fixtures of the audit (./fixtures): the control forms compile, and each
# feature is rejected with the stated text. What the compiler said is kept in
# target/logs/fixtures/<name>.txt; the summary is target/logs/fixtures.txt.
#
#   bash fixtures.sh            stable
#   bash fixtures.sh nightly    another toolchain
#
# It also runs the three fixtures the crate added for decision 1 (tests/fixtures of the crate,
# only read) and keeps the full text of their rejections, to be read for what they tell a mod
# author: target/logs/fixtures/crate-<name>.txt.
set -u
cd "$(dirname "$0")"
TOOLCHAIN="${1:-stable}"
LOGS=target/logs/fixtures
mkdir -p "$LOGS"
OUT=target/logs/fixtures-$TOOLCHAIN.txt
: > "$OUT"
say() { echo "$@" | tee -a "$OUT"; }
failed=0

say "== $(rustc +$TOOLCHAIN --version)"
if cargo +$TOOLCHAIN check -p fixtures --color never > "$LOGS/control.txt" 2>&1; then
    say "FIXTURE control: compiles ($(grep -c '^warning' "$LOGS/control.txt") warnings)"
else
    say "FIXTURE control: DOES NOT COMPILE (see $LOGS/control.txt)"
    failed=1
fi

expect() { # <feature> <text the compiler must print>...
    local feature="$1" log="$LOGS/$1.txt" missing=""
    shift
    if cargo +$TOOLCHAIN check -p fixtures --features "$feature" --color never > "$log" 2>&1; then
        say "FIXTURE $feature: COMPILED, but must not"
        failed=1
        return
    fi
    for wanted in "$@"; do
        grep -qF -- "$wanted" "$log" || missing="$missing [$wanted]"
    done
    if [ -n "$missing" ]; then
        say "FIXTURE $feature: rejected, but without$missing: $(grep -m1 '^error' "$log")"
        failed=1
    else
        say "FIXTURE $feature: rejected ($(grep -c '^error\[' "$log") errors): $(grep -m1 '^error' "$log")"
    fi
}

# Decision 1: every call that registers a closure asks for `Send + Sync`.
for feature in captures_rc_attach captures_rc_attached_on captures_rc_attached_on_mut captures_rc_builder_on captures_rc_builder_on_mut; do
    expect "$feature" 'error[E0277]' '`Rc<Cell<u32>>` cannot be sent between threads safely' '`Rc<Cell<u32>>` cannot be shared between threads safely' 'required by a bound introduced by this call'
done
expect captures_cell 'error[E0277]' '`Cell<u32>` cannot be shared between threads safely'
expect captures_rc_sink 'error[E0277]' '`Rc<RefCell<Vec<String>>>` cannot be sent between threads safely' 'required because it appears within the type `Option<Rc<RefCell<Vec<String>>>>`'
# Decision 1: a scope stays on its thread.
expect scope_moved_to_thread 'error[E0277]' 'cannot be sent between threads safely' 'thread::spawn(move || Scope::child_count(&doc))'
expect scope_shared_with_scoped_thread 'error[E0277]' 'cannot be shared between threads safely'
expect scope_sent_through_channel 'error[E0277]' 'cannot be sent between threads safely'
expect scope_in_mutex_to_thread 'error[E0277]' 'cannot be sent between threads safely'
expect scope_in_static 'error[E0277]' 'cannot be sent between threads safely'
expect children_sent_to_scoped_thread 'error[E0277]' 'cannot be sent between threads safely'
# Decision 2.
expect old_call_forms 'error[E0599]' 'no method named `emit` found' 'no method named `child_count` found' 'this is an associated function, not a method' 'use associated function syntax instead'
expect scope_trait_method_hides 'error[E0061]' 'this method takes 1 argument but 0 arguments were supplied'
expect parent_method_by_value 'error[E0507]' 'cannot move out of dereference of `di::Scope<Token>`'
# The crate docs.
expect must_use_statement 'unused `di::Scope` that must be used' 'unused boxed `di::Scope` that must be used' 'a scope that is not kept drops its parent and its children at once'
expect registry_registers 'error[E0599]' 'no method named `attach` found for struct `Registry`' 'no method named `attach` found for struct `Cx' 'no method named `max_depth` found for struct `Registry`'

say "== the fixtures the crate added for decision 1, with the full text of the compiler"
CRATE_FIXTURES=../../../tests/fixtures
for feature in constructor_captures_rc hook_captures_rc scope_sent_to_thread scope_is_not_send; do
    log="$LOGS/crate-$feature.txt"
    if cargo +$TOOLCHAIN check --offline --manifest-path "$CRATE_FIXTURES/Cargo.toml" --target-dir target/crate-fixtures --features "$feature" --color never > "$log" 2>&1; then
        say "CRATE FIXTURE $feature: COMPILED, but must not"
        failed=1
    else
        say "CRATE FIXTURE $feature: rejected ($(grep -c '^error\[' "$log") errors, $(wc -l < "$log") lines): $(grep -m1 '^error' "$log")"
    fi
done
say "== $([ $failed = 0 ] && echo "all fixtures as expected" || echo "SOME FIXTURES NOT AS EXPECTED")"
exit $failed
