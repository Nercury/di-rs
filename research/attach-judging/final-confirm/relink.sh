#!/usr/bin/env bash
# Link layouts: what the build's way of making them does on this toolchain, and builds whose
# code does lie at other addresses.
#
# The `layouts` binary of the build under test (and ../final-audit/layouts.ps1) build an
# executable again with RUSTFLAGS=--cfg layout_<n> and state that this changes the hash in
# every symbol name and so the order in which the linker places the functions. Three ways are
# compared here, on the build's own `measure` and `versus` and on the comparison of this
# directory (`versus-order`), each built into a target directory of its own below ./target:
#
# 1. RUSTFLAGS=--cfg layout_<n>, the build's way (target/samecode-<n>, `measure` only).
# 2. RUSTFLAGS=-C metadata=layout<n>, which is part of what rustc hashes into symbol names and
#    type ids (target/versus-ids-<n>, target/ids-<n>).
# 3. RUSTFLAGS=-C link-arg=/FUNCTIONPADMIN:<bytes>, which makes the linker leave that many
#    bytes in front of every function (target/versus-pad-<bytes>, target/pad-<bytes>).
#
# For each it prints in how many bytes the executable differs from the plain build, per section
# (tools/pediff.py), and, from the linker's map files, how many functions lie at another
# address (tools/mapdiff.py). Every build of this script also asks the linker for a map file;
# that alone leaves the code as it is (the first line printed shows it).
#
#   bash relink.sh                 needs build-checks.sh to have built the plain executables
#   pwsh -File timings.ps1 -Programs versus-pad-16,versus-pad-40,pad-16,pad-40 -Rows use
set -u
cd "$(dirname "$0")"
HERE="$(pwd)"
ATTACH="$HERE/../../attach"
EXE=""
case "$(uname -s)" in MINGW* | MSYS* | CYGWIN*) EXE=.exe ;; esac
MAP="-C link-arg=/MAP"

build() { # <flags> <target dir> <versus|versus-order|measure>
    local flags="$1" target="$HERE/target/$2"
    case "$3" in
        versus) (cd "$ATTACH/versus" && RUSTFLAGS="$flags" cargo +stable build --release --bin versus --target-dir "$target") ;;
        measure) (cd "$ATTACH" && RUSTFLAGS="$flags" cargo +stable build --release -p measure --bin measure --target-dir "$target") ;;
        versus-order) RUSTFLAGS="$flags" cargo +stable build --release -p versus-order --target-dir "$target" ;;
    esac > /dev/null 2>&1 || echo "FAILED: $3 with $flags"
}
map_of() { find "target/$1/release/build" -name '*.map' | head -1; }
against() { # <label> <reference dir> <dir> <exe name>
    echo "$1: $(python tools/pediff.py "target/$2/release/$4$EXE" "target/$3/release/$4$EXE")"
    echo "    $(python tools/mapdiff.py "$(map_of "$2")" "$(map_of "$3")")"
}

build "$MAP" ref-versus versus
build "$MAP" ref-order versus-order
echo "REFERENCE versus-order, as build-checks built it against the same with a map file: $(python tools/pediff.py "target/release/versus-order$EXE" "target/ref-order/release/versus-order$EXE")"

echo "== 1. RUSTFLAGS=--cfg layout_<n>, the way of the build's layouts binary"
build "--cfg layout_1 $MAP" samecode-1 measure
build "--cfg layout_2 $MAP" samecode-2 measure
against "SAMECODE measure, --cfg layout_1 against --cfg layout_2" samecode-1 samecode-2 measure

echo "== 2. RUSTFLAGS=-C metadata=layout<n>: other type ids and symbol hashes"
for n in 1 2 3; do
    build "-C metadata=layout$n $MAP" "versus-ids-$n" versus
    against "IDS versus $n against plain" ref-versus "versus-ids-$n" versus
    build "-C metadata=layout$n $MAP" "ids-$n" versus-order
    against "IDS versus-order $n against plain" ref-order "ids-$n" versus-order
done

echo "== 3. RUSTFLAGS=-C link-arg=/FUNCTIONPADMIN:<bytes>: every function moved"
for bytes in 16 40 72; do
    build "-C link-arg=/FUNCTIONPADMIN:$bytes $MAP" "versus-pad-$bytes" versus
    against "PAD versus $bytes against plain" ref-versus "versus-pad-$bytes" versus
    build "-C link-arg=/FUNCTIONPADMIN:$bytes $MAP" "pad-$bytes" versus-order
    against "PAD versus-order $bytes against plain" ref-order "pad-$bytes" versus-order
done
