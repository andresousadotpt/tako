use std::process::ExitCode;

fn main() -> ExitCode {
    tako_testkit::fake_cli::run().unwrap_or_else(|error| {
        eprintln!("fake-cli: {error}");
        ExitCode::FAILURE
    })
}
