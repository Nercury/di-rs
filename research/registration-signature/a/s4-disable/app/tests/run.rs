#[test]
fn run() {
    assert_eq!(
        app::run(),
        [
            "main 800x600 dark resizes=0 status[clock] db[db://local] dict[en]",
            "main 640x480 dark resizes=2 status[clock] db[db://local] dict[en]",
            "clock dropped",
            "statusbar dropped",
            "logger: closed after 2 resizes",
            "window dropped",
        ]
    );
}
