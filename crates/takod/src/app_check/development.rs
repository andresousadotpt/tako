use std::fs;
use std::path::Path;

use tako_platform::caller::AuditToken;

use super::{AppRule, Refusal, TEAM_ID};

const APP_PROGRAM: &str = "tako-app";
const _: () = assert!(
    TEAM_ID.is_none(),
    "a build with TAKO_TEAM_ID can't hold the check for development builds"
);

pub fn app_next_to_takod() -> AppRule {
    match std::env::current_exe() {
        Ok(takod) => AppRule::Development(takod.with_file_name(APP_PROGRAM)),
        Err(_) => AppRule::NoProgram,
    }
}

pub fn check_app(caller: &AuditToken, app: &Path) -> Result<(), Refusal> {
    if fs::canonicalize(caller.program()?)? != fs::canonicalize(app)? {
        return Err(Refusal::because("the program isn't the app"));
    }
    if caller.runs_only_signed_code()? {
        Ok(())
    } else {
        Err(Refusal::AppNotSigned)
    }
}

pub fn check_this_process(caller: &AuditToken) -> Result<(), Refusal> {
    if caller.process_id() == std::process::id() {
        Ok(())
    } else {
        Err(Refusal::because("the caller isn't this process"))
    }
}
