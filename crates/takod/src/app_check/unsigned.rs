use std::path::Path;
use std::{fs, io};

use tako_platform::caller::AuditToken;

use super::{AppRule, TEAM_ID, refusal};

const APP_PROGRAM: &str = "tako-app";
const _: () = assert!(
    TEAM_ID.is_none(),
    "a build with TAKO_TEAM_ID can't hold the check for development builds"
);

pub fn app_next_to_takod() -> AppRule {
    match std::env::current_exe() {
        Ok(takod) => AppRule::Program(takod.with_file_name(APP_PROGRAM)),
        Err(_) => AppRule::NoProgram,
    }
}

pub fn is_program(caller: &AuditToken, app: &Path) -> io::Result<()> {
    if fs::canonicalize(caller.program()?)? == fs::canonicalize(app)? {
        Ok(())
    } else {
        Err(refusal("the program isn't the app"))
    }
}
