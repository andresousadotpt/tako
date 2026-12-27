mod astro;
mod check;
mod comment;
mod exceptions;
mod grammar;
mod kind;
mod plain;
mod repo;

use std::path::Path;
use std::process::ExitCode;

use exceptions::Exceptions;

const ROOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
const WHAT_TO_DO: &str = "\
Code comments are banned. Remove each one, and make the code clear with a better name or a small function.
If one is strictly necessary, ask the user to approve it. See AGENTS.md, \"Code comments\".";

fn main() -> ExitCode {
    match find_problems(Path::new(ROOT)) {
        Ok(problems) if problems.is_empty() => ExitCode::SUCCESS,
        Ok(problems) => {
            eprintln!("{}\n\n{WHAT_TO_DO}", problems.join("\n"));
            ExitCode::FAILURE
        }
        Err(problem) => {
            eprintln!("{problem}");
            ExitCode::FAILURE
        }
    }
}

fn find_problems(root: &Path) -> Result<Vec<String>, String> {
    let list = std::fs::read_to_string(root.join(exceptions::FILE))
        .map_err(|error| format!("{}: {error}", exceptions::FILE))?;
    let exceptions = Exceptions::read(&list)?;
    Ok(check::problems(&repo::files(root)?, &exceptions))
}
