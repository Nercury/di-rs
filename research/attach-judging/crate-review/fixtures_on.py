"""Runs the crate's must-not-compile fixtures on another toolchain than the declared one.

`tests/must_not_compile.rs` of the crate runs `cargo check` on `tests/fixtures` without
`--ignore-rust-version`, so on a toolchain below the declared rust-version every fixture test
fails at cargo's version gate and says nothing about the compiler's text. This script does what
that test does (control form compiles, rejected form fails with every expected text), with the
gate switched off, and reads the expected texts from the test itself.

Usage, from anywhere:  python fixtures_on.py <toolchain>      e.g. 1.98.1, 1.88, stable, nightly
Builds into ./target/fixtures-<toolchain> next to this script.
"""

import re
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
CRATE = HERE.parent.parent.parent
FIXTURES = CRATE / "tests" / "fixtures" / "Cargo.toml"
TEST = CRATE / "tests" / "must_not_compile.rs"


def expectations():
    """The fixtures of the `fixtures! { .. }` block: name -> expected texts."""
    source = TEST.read_text(encoding="utf-8")
    block = source[source.index("\nfixtures! {") :]
    block = block[: block.index("\n}\n")]
    found = {}
    for match in re.finditer(r"^    (\w+): \[(.*?)\],$", block, re.S | re.M):
        texts = re.findall(r'"((?:[^"\\]|\\.)*)"', match.group(2))
        found[match.group(1)] = [text.replace('\\"', '"') for text in texts]
    return found


def check(toolchain, feature):
    command = [
        "cargo",
        f"+{toolchain}",
        "check",
        "--offline",
        "--quiet",
        "--color",
        "never",
        "--ignore-rust-version",
        "--manifest-path",
        str(FIXTURES),
        "--target-dir",
        str(HERE / "target" / f"fixtures-{toolchain}"),
    ]
    if feature:
        command += ["--features", feature]
    done = subprocess.run(command, capture_output=True, text=True, encoding="utf-8", errors="replace")
    return done.returncode == 0, done.stderr


def main():
    toolchain = sys.argv[1] if len(sys.argv) > 1 else "stable"
    expected = expectations()
    compiled, printed = check(toolchain, None)
    print(f"{toolchain}: control forms {'compile' if compiled else 'DO NOT COMPILE'}")
    if not compiled:
        print(printed)
        return 1
    failures = 0
    for name, texts in expected.items():
        compiled, printed = check(toolchain, name)
        missing = [text for text in texts if text not in printed]
        if compiled:
            failures += 1
            print(f"  FAIL {name}: compiles in the form that has to be rejected")
        elif missing:
            failures += 1
            print(f"  FAIL {name}: rejected, but without {missing}")
            logs = HERE / "target" / "logs" / f"fixtures-{toolchain}"
            logs.mkdir(parents=True, exist_ok=True)
            (logs / f"{name}.txt").write_text(printed, encoding="utf-8")
        else:
            print(f"  ok   {name}")
    print(f"{toolchain}: {len(expected)} fixtures, {failures} without the expected text")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
