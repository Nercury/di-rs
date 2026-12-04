//! What a package of `di` holds.
//!
//! The repository holds more than the crate. The `include` list of the manifest names what goes
//! into a package: the library, its example, the tests that need the library alone, the readme
//! and the licences. This test asks the `cargo` that runs it what it would package, and looks
//! at every file.
//!
//! It runs cargo, like `must_not_compile.rs`, and stays out of the package with it.

use std::ffi::OsString;
use std::path::Path;
use std::process::Command;

/// The files of a package of this crate as `cargo package --list` names them, with `/` between
/// the parts of a path.
fn packaged() -> Vec<String> {
    // The cargo that runs this test; if the test was started without one, the cargo that
    // built it.
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| OsString::from(env!("CARGO")));
    // `--allow-dirty`: the list is wanted for the files as they are, committed or not.
    let output = Command::new(cargo)
        .args(["package", "--list", "--allow-dirty", "--offline"])
        .args(["--color", "never", "--manifest-path"])
        .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml"))
        .output()
        .expect("cargo starts");
    assert!(
        output.status.success(),
        "`cargo package --list` failed:\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .map(|file| file.trim().replace('\\', "/"))
        .filter(|file| !file.is_empty())
        .collect()
}

/// The tests in `tests` that run cargo themselves. They are not packaged.
const RUN_CARGO: [&str; 2] = ["tests/must_not_compile.rs", "tests/package.rs"];

#[test]
fn a_package_holds_the_crate_and_nothing_else() {
    let files = packaged();
    let has = |wanted: &str| files.iter().any(|file| file == wanted);

    // In the root: what cargo writes into every package, the readme and the licences.
    let root = [
        ".cargo_vcs_info.json",
        "Cargo.lock",
        "Cargo.toml",
        "Cargo.toml.orig",
        "LICENSE-APACHE",
        "LICENSE-MIT",
        "README.md",
    ];
    let strays: Vec<&String> = files
        .iter()
        .filter(|file| {
            let of_the_crate = ["src/", "examples/", "tests/"]
                .iter()
                .any(|directory| file.starts_with(directory));
            !of_the_crate && !root.contains(&file.as_str())
        })
        .collect();
    assert!(
        strays.is_empty(),
        "a package would hold files that are not the crate: {strays:?}"
    );

    for needed in [
        "Cargo.toml",
        "README.md",
        "LICENSE-APACHE",
        "LICENSE-MIT",
        "src/lib.rs",
        "examples/editor.rs",
    ] {
        assert!(has(needed), "a package would lack {needed}: {files:?}");
    }

    // The fixtures are a package of their own, and the tests that run cargo need them or the
    // repository: neither is packaged.
    let fixtures: Vec<&String> = files
        .iter()
        .filter(|file| file.starts_with("tests/fixtures/"))
        .collect();
    assert!(fixtures.is_empty(), "packaged fixtures: {fixtures:?}");
    for test in RUN_CARGO {
        assert!(!has(test), "{test} runs cargo and is packaged");
    }
}

#[test]
fn every_other_test_and_what_it_includes_is_packaged() {
    let files = packaged();
    let tests = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let mut expected = vec!["tests/common/mod.rs".to_string()];
    for entry in std::fs::read_dir(tests).expect("the tests directory") {
        let name = entry.expect("a directory entry").file_name();
        let Some(name) = name.to_str().filter(|name| name.ends_with(".rs")) else {
            continue;
        };
        let test = format!("tests/{name}");
        if !RUN_CARGO.contains(&test.as_str()) {
            expected.push(test);
        }
    }
    for test in &expected {
        assert!(
            files.contains(test),
            "{test} is missing from a package: {files:?}"
        );
    }
}
