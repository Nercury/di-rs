//! Dev-dependencies are passed to test targets only, so scan-toml writes them to a separate
//! file that tests include next to the main one.
include!(concat!(env!("OUT_DIR"), "/features.rs"));
include!(concat!(env!("OUT_DIR"), "/dev_features.rs"));

#[test]
fn dev_dependency_is_linked_in_tests() {
    let linked = registry::linked();
    println!("LINKED app=app-toml-integration-test features=[{}]", linked.join(","));
    assert!(linked.contains(&"feat-dev"), "{linked:?}");
    assert!(linked.contains(&"feat-plain"), "{linked:?}");
}
