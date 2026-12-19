pub const HELLO: &str = "takod.hello";
pub const PING: &str = "takod.ping";
pub const STATUS: &str = "takod.status";
pub const QUIT_WHEN_IDLE: &str = "takod.quit_when_idle";
pub const STATUS_CHANGED: &str = "takod.status_changed";
pub const STOPPING: &str = "takod.stopping";
pub const STOP_ALL: &str = "takod.stop_all";
pub const SESSION_OPEN: &str = "session.open";
pub const SESSION_LIST: &str = "session.list";
pub const APP_SHOW_SESSION: &str = "app.show_session";
pub const SECRET_SET: &str = "secret.set";
pub const SECRET_CHECK: &str = "secret.check";
pub const SECRET_DELETE: &str = "secret.delete";
pub const SETTINGS_GET: &str = "settings.get";
pub const SETTINGS_SET: &str = "settings.set";
pub const SETTINGS_CHANGED: &str = "settings.changed";
pub const FILE_FAILED: &str = "file.failed";
pub const REPO_IDENTIFY: &str = "repo.identify";
pub const FILEVAULT_CHECK: &str = "filevault.check";
pub const DOCS_SEARCH: &str = "docs.search";
pub const CODE_SEARCH: &str = "code.search";
pub const INDEX_STATUS: &str = "index.status";
pub const INDEX_REBUILD: &str = "index.rebuild";
pub const INDEX_PROGRESS: &str = "index.progress";
pub const AGENT_LIST: &str = "agent.list";
pub const AGENT_FETCH: &str = "agent.fetch";
pub const AGENT_CHANGED: &str = "agent.changed";

pub const STABLE_CORE: [&str; 6] = [
    HELLO,
    PING,
    STATUS,
    QUIT_WHEN_IDLE,
    STATUS_CHANGED,
    STOPPING,
];

pub fn is_stable_core(method: &str) -> bool {
    STABLE_CORE.contains(&method)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stable_core_holds_hello_ping_status_and_quit_when_idle() {
        assert!(is_stable_core(HELLO));
        assert!(is_stable_core(PING));
        assert!(is_stable_core(STATUS));
        assert!(is_stable_core(QUIT_WHEN_IDLE));
    }

    #[test]
    fn stable_core_leaves_out_the_m1_methods() {
        assert!(!is_stable_core(STOP_ALL));
        assert!(!is_stable_core(SESSION_OPEN));
        assert!(!is_stable_core(SESSION_LIST));
        assert!(!is_stable_core(APP_SHOW_SESSION));
        assert!(!is_stable_core(SECRET_SET));
    }
}
