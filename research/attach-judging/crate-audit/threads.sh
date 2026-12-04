#!/usr/bin/env bash
# Decision 1 at run time: the islands tests in both profiles, then the thread timings.
#
#   bash threads.sh [tag]      transcripts target/logs/threads-tests.txt and
#                              target/logs/threads-<tag>.txt, table target/logs/threads-<tag>-table.txt
#   bash threads.sh tests      the tests only
#
# The timings start target/release/threads.exe directly; it pins itself (see its docs) and
# needs a machine that does nothing else: read its numbers with the load of the machine in mind.
set -u
cd "$(dirname "$0")"
TAG="${1:-t1}"
LOGS=target/logs
mkdir -p "$LOGS"
EXE=""
case "$(uname -s)" in MINGW* | MSYS* | CYGWIN*) EXE=.exe ;; esac

: > "$LOGS/threads-tests.txt"
for flag in "" "--release"; do
    cargo +stable test $flag -p threads --test islands --color never >> "$LOGS/threads-tests.txt" 2>&1
    echo "TESTS islands ${flag:-debug}: exit $?: $(grep -E '^test result' "$LOGS/threads-tests.txt" | tail -1)"
done
[ "$TAG" = tests ] && exit 0

cargo +stable build --release -p threads 2>&1 | tail -1
"target/release/threads$EXE" > "$LOGS/threads-$TAG.txt" 2>&1
echo "TIMINGS exit $?"
python tools/threads.py "$LOGS/threads-$TAG.txt" | tee "$LOGS/threads-$TAG-table.txt"
