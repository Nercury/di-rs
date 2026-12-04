//! Uses of `di` that the compiler has to reject.
//!
//! The uses are the fixtures in `tests/fixtures`, a crate of its own with one cargo feature per
//! fixture. Without features it holds every fixture in its control form, which compiles; a
//! feature switches one fixture to the form that must not. Each test here type-checks that crate
//! with one feature and requires two things: that the control forms compile, so that a fixture
//! which is broken in some other way does not pass as rejected, and that what the compiler says
//! about the rejected form contains the stated text.
//!
//! The text is what stays the same from one toolchain to the next: the error code, a phrase
//! that rustc or `di` words the same way on every toolchain this was run on and, where the
//! message does not name its cause, the line of the fixture that it quotes.
//!
//! The checks run the `cargo` that runs this test, offline, with a target directory of their own
//! below the one of `di`. They take no dependency and leave the fixtures' `Cargo.lock` behind,
//! which `tests/fixtures/.gitignore` covers.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, OnceLock, PoisonError};

/// The directory of the fixtures crate.
fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
}

/// Type-checks the fixtures crate with `feature`, or in its control forms without one. Returns
/// whether it compiled, and what cargo and the compiler printed.
fn check(feature: Option<&str>) -> (bool, String) {
    // One check at a time. They share a target directory, where cargo would make them wait for
    // each other anyway.
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    let _running = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);

    // The cargo that runs this test; if the test was started without one, the cargo that
    // built it.
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| OsString::from(env!("CARGO")));
    let mut command = Command::new(cargo);
    command
        .args(["check", "--offline", "--quiet", "--color", "never"])
        .arg("--manifest-path")
        .arg(fixtures().join("Cargo.toml"))
        .arg("--target-dir")
        .arg(Path::new(env!("CARGO_TARGET_TMPDIR")).join("fixtures"));
    if let Some(feature) = feature {
        command.args(["--features", feature]);
    }
    let output = command.output().expect("cargo starts");
    let printed = String::from_utf8_lossy(&output.stderr).into_owned();
    (output.status.success(), printed)
}

/// Whether the fixtures compile in their control forms: checked once, for all tests. The error
/// is what the compiler printed.
fn control() -> &'static Result<(), String> {
    static CONTROL: OnceLock<Result<(), String>> = OnceLock::new();
    CONTROL.get_or_init(|| match check(None) {
        (true, _) => Ok(()),
        (false, printed) => Err(printed),
    })
}

/// Requires that the fixture `name` is rejected in the form its feature switches to, and that
/// the compiler's output contains every text of `expected`.
fn rejected(name: &str, expected: &[&str]) {
    if let Err(printed) = control() {
        panic!("the fixtures do not compile in their control forms:\n{printed}");
    }
    let (compiled, printed) = check(Some(name));
    assert!(
        !compiled,
        "tests/fixtures/src/{name}.rs compiles in the form that has to be rejected"
    );
    for text in expected {
        assert!(
            printed.contains(text),
            "tests/fixtures/src/{name}.rs is rejected, but without `{text}`:\n{printed}"
        );
    }
}

/// One test per fixture, named like the fixture and its feature, and the list of their names.
macro_rules! fixtures {
    ($( $(#[$attribute:meta])* $name:ident: [$($expected:literal),+ $(,)?], )+) => {
        $(
            $(#[$attribute])*
            #[test]
            fn $name() {
                rejected(stringify!($name), &[$($expected),+]);
            }
        )+

        /// The fixtures that have a test.
        const TESTED: &[&str] = &[$(stringify!($name)),+];
    };
}

fixtures! {
    /// Registering through the registry: it has no method for it.
    register_after_lock: [
        "error[E0599]",
        "no method named `attach` found for struct `Registry`",
    ],
    /// Registering through the builder after `build` consumed it.
    builder_after_lock: ["error[E0382]", "borrow of moved value: `builder`"],
    /// A hook for an event of another parent type than the mod's.
    wrong_parent_hook: ["error[E0271]", "expected `Panel`, found `Window`"],
    /// An event emitted on a scope of another parent type.
    wrong_parent_emit: [
        "error[E0308]",
        "expected `&Scope<Window>`, found `&Scope<Panel>`",
    ],
    /// A constructor whose parent type is written nowhere.
    missing_parent_annotation: ["error[E0282]", "type annotations needed"],
    /// A hook kept in a variable without its parameter types.
    hook_in_variable: ["error[E0282]", "type annotations needed"],
    /// A hook of a shared event that changes its child and the parent.
    shared_hook_mutates: [
        "error[E0594]",
        "cannot assign to `counter.0`, which is behind a `&` reference",
        "error[E0596]",
        "cannot borrow `window.title` as mutable, as it is behind a `&` reference",
    ],
    /// A hook of a shared event that counts in a plain field of its child.
    shared_hook_state: [
        "error[E0594]",
        "cannot assign to `renders.0`, which is behind a `&` reference",
    ],
    /// An exclusive event emitted through `&Scope`.
    exclusive_through_shared: ["error[E0308]", "types differ in mutability"],
    /// An exclusive event whose arguments lend the scope it is emitted on. A shared event can
    /// lend its scope that way, which is how a hook gets at it.
    exclusive_lends_scope: [
        "error[E0502]",
        "cannot borrow `canvas` as immutable because it is also borrowed as mutable",
    ],
    /// `on` for an exclusive event and `on_mut` for a shared one: `di` words the error and
    /// names the method to use.
    wrong_event_kind: [
        "error[E0277]: `Resized` is not a shared event",
        "register its hooks with `on_mut` and emit it with `emit_mut`",
        "error[E0277]: `Render` is not an exclusive event",
        "register its hooks with `on` and emit it with `emit`",
    ],
    /// `emit` for an exclusive event and `emit_mut` for a shared one.
    wrong_event_kind_emit: [
        "error[E0277]: `Moved` is not a shared event",
        "register its hooks with `on_mut` and emit it with `emit_mut`",
        "error[E0277]: `Drawn` is not an exclusive event",
        "register its hooks with `on` and emit it with `emit`",
    ],
    /// An emit of an event whose arguments only the crate that defines it can construct.
    foreign_emit: ["error[E0639]", "cannot create non-exhaustive struct"],
    /// A child that borrows from its parent.
    child_borrows_parent: [
        "lifetime may not live long enough",
        "returning this value requires that `'1` must outlive `'2`",
    ],
    /// A child found through `Scope::parts` that is returned together with the parent. It
    /// borrows from the `Children` handle, which stays behind in the function.
    child_outlives_children: [
        "error[E0515]",
        "cannot return value referencing local variable `children`",
    ],
    /// A parent type that borrows.
    borrowed_parent: ["error[E0521]", "must outlive `'static`"],
    /// A constructor that drops the scope it created, as a statement and inside a `Box`. The
    /// lint is `unused_must_use`, which the fixture denies; its note is the one of `Scope`.
    stray_semicolon: [
        "unused `di::Scope` that must be used",
        "unused boxed `di::Scope` that must be used",
        "a scope that is not kept drops its parent and its children at once",
    ],
    /// A scope of a parent type that is `Send + Sync` is neither. The error names the type that
    /// keeps the children, so the test also looks for the two lines it is raised for.
    scope_is_not_send: [
        "error[E0277]",
        "cannot be sent between threads safely",
        "assert_send::<di::Scope<P>>();",
        "cannot be shared between threads safely",
        "assert_sync::<di::Scope<P>>();",
    ],
    /// A scope moved into the closure of another thread.
    scope_sent_to_thread: [
        "error[E0277]",
        "cannot be sent between threads safely",
        "thread::spawn(move || Scope::child_count(&document))",
    ],
    /// A registered constructor that captures an `Rc`.
    constructor_captures_rc: [
        "error[E0277]",
        "`Rc<Cell<u32>>` cannot be sent between threads safely",
        "`Rc<Cell<u32>>` cannot be shared between threads safely",
    ],
    /// A registered hook that captures an `Rc`.
    hook_captures_rc: [
        "error[E0277]",
        "`Rc<Cell<u32>>` cannot be sent between threads safely",
        "`Rc<Cell<u32>>` cannot be shared between threads safely",
    ],
    /// A context and a scope under `catch_unwind` without `AssertUnwindSafe`. Neither is
    /// `UnwindSafe`; the error names the types they keep, in words that differ between
    /// toolchains, so the test looks for the two notes that name the context and the scope.
    unwind_needs_assert: [
        "error[E0277]",
        "required for `&Cx<'_>` to implement `UnwindSafe`",
        "required for `&di::Scope<unwind_needs_assert::Document>` to implement `UnwindSafe`",
    ],
    /// A constructor for `attach` that returns a `Result`: the child type fits two kinds of
    /// `di::Child`, and the note lists them.
    attach_returns_result: [
        "error[E0283]",
        "cannot infer type of the type parameter `NotAFutureOrResult` declared on the method \
         `attach`",
        "di::Child<ResultNeedsTryAttach>",
    ],
    /// A closure for `attach` that returns an `async` block. Stable Rust words it as E0282
    /// without the note, nightly as E0283 with it; the type parameter is named by both.
    attach_returns_future: [
        "type annotations needed",
        "cannot infer type of the type parameter `NotAFutureOrResult` declared on the method \
         `attach`",
    ],
    /// Constructors for `attach` that return a boxed future and the future of an `async fn`.
    attach_returns_boxed_future: [
        "error[E0283]",
        "cannot infer type of the type parameter `NotAFutureOrResult` declared on the method \
         `attach`",
        "di::Child<FutureNeedsAttachAsync>",
    ],
    /// An async closure for `attach_async` whose output is a `Result`.
    attach_async_returns_result: [
        "error[E0283]",
        "cannot infer type of the type parameter `NotAFutureOrResult` declared on the method \
         `attach_async`",
        "di::Child<ResultNeedsTryAttach>",
    ],
    /// An error type of `try_attach` that is not a `std::error::Error`.
    try_attach_string_error: [
        "error[E0277]",
        "the trait bound `String: std::error::Error` is not satisfied",
    ],
    /// `?` in a constructor passed to `attach`.
    question_mark_in_attach: [
        "error[E0277]",
        "the `?` operator can only be used in a closure that returns `Result`",
    ],
    /// The future of `create_async` where something asks for `Send`. The error names what the
    /// scope keeps, in words that differ between toolchains, so the test also looks for the line.
    create_async_send: [
        "error[E0277]",
        "cannot be sent between threads safely",
        "send(cx.create_async(Window));",
    ],
    /// An async constructor that captures an `Rc`.
    async_closure_captures_rc: [
        "error[E0277]",
        "`Rc<String>` cannot be sent between threads safely",
        "`Rc<String>` cannot be shared between threads safely",
    ],
    /// An async closure passed to `attach`. Stable Rust reports the kind that cannot be
    /// inferred (E0282), nightly a mismatch of the closure's output (E0271); both quote the line.
    async_closure_to_attach: [
        "type",
        "builder.attach(async |_, window: &mut Window| window.width);",
    ],
    /// `add` of a type that is not a plugin: `di` words the error and says what a plugin is.
    add_non_plugin: [
        "error[E0277]: `add_non_plugin::NotPlugin` is not a plugin",
        "a mod crate exports its registration as",
    ],
    /// `add` of a registration function.
    add_registration_function: [
        "error[E0277]",
        "{add_registration_function::register}` is not a plugin",
    ],
    /// `require` of a type that is not a plugin.
    require_non_plugin: ["error[E0277]: `require_non_plugin::NotPlugin` is not a plugin"],
    /// A plugin whose `register` takes `&self`.
    plugin_register_by_reference: [
        "error[E0053]",
        "expected signature `fn(LabelPlugin, &mut Builder)`",
    ],
}

/// A fixture is a module of the fixtures crate, a feature of its name and a test of its name.
/// One without a test would never be compiled in the form that has to be rejected.
#[test]
fn every_fixture_has_a_feature_and_a_test() {
    let sorted = |mut names: Vec<String>| {
        names.sort();
        names
    };

    let manifest = std::fs::read_to_string(fixtures().join("Cargo.toml")).expect("the manifest");
    let features: Vec<String> = manifest
        .lines()
        .skip_while(|line| line.trim() != "[features]")
        .skip(1)
        .take_while(|line| !line.starts_with('['))
        .filter_map(|line| line.strip_suffix(" = []"))
        .map(str::to_string)
        .collect();

    let modules: Vec<String> = std::fs::read_dir(fixtures().join("src"))
        .expect("the sources of the fixtures")
        .map(|entry| entry.expect("a directory entry").file_name())
        .filter_map(|file| Some(file.to_str()?.strip_suffix(".rs")?.to_string()))
        .filter(|module| module != "lib")
        .collect();

    let tested = sorted(TESTED.iter().map(|name| name.to_string()).collect());
    assert_eq!(sorted(features), tested, "the features of tests/fixtures");
    assert_eq!(sorted(modules), tested, "the modules of tests/fixtures/src");
}
