#!/usr/bin/env bash
# Runs the two timing programs several times and keeps every pass with the machine load around it:
#
#   bash timings.sh [passes]       (default 3; a pass takes about 8 minutes)
#   python tools/tabulate.py target/logs/timings-*.txt [--max-load 25]
#
# The programs pin themselves (see bench/src/lib.rs), but other work on the machine still shows:
# `tabulate.py` takes each row's fastest pass and can leave out passes that started on a busy
# machine.
S="$(cd "$(dirname "$0")" && pwd)"
cd "$S" || exit 1
mkdir -p target/logs
cargo +stable build --release -p evo-bench 2>&1 | tail -1
load() { powershell -NoProfile -Command "(1..4 | ForEach-Object { (Get-CimInstance Win32_Processor).LoadPercentage; Start-Sleep -Milliseconds 250 } | Measure-Object -Average).Average" 2>/dev/null | tr -d '\r'; }
passes="${1:-3}"
first=$(ls target/logs/timings-*.txt 2>/dev/null | wc -l)
for pass in $(seq 1 "$passes"); do
    log="target/logs/timings-$((first + pass)).txt"
    {
        echo "LOAD before single: $(load)"
        target/release/single.exe
        echo "LOAD before threads: $(load)"
        target/release/threads.exe
        echo "LOAD after: $(load)"
    } > "$log"
    echo "$log: load $(grep '^LOAD' "$log" | sed 's/LOAD //' | tr '\n' ';')"
done
