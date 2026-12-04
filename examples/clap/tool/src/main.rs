use std::process::ExitCode;

use tool::App;
use tool_core::Console;

fn main() -> ExitCode {
    let app = App::new();
    let code = app.run(std::env::args_os(), Console::stdio());
    for event in app.telemetry().take() {
        eprintln!(
            "[telemetry] {} {} in {:?}",
            event.command, event.outcome, event.took
        );
    }
    ExitCode::from(code)
}
