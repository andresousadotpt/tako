use std::process::ExitCode;

fn main() -> ExitCode {
    match tako_testkit::fake_model::run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("fake-model: {error}");
            ExitCode::FAILURE
        }
    }
}
