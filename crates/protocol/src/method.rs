pub const HELLO: &str = "takod.hello";
pub const PING: &str = "takod.ping";
pub const STATUS: &str = "takod.status";
pub const QUIT_WHEN_IDLE: &str = "takod.quit_when_idle";
pub const STATUS_CHANGED: &str = "takod.status_changed";
pub const STOPPING: &str = "takod.stopping";
pub const STOP_ALL: &str = "takod.stop_all";
pub const SESSION_OPEN: &str = "session.open";
pub const SESSION_LIST: &str = "session.list";
pub const APP_SHOW: &str = "app.show";
pub const APP_IN_FRONT: &str = "app.in_front";
pub const NOTIFICATION_LISTEN: &str = "notification.listen";
pub const NOTIFICATION_POST: &str = "notification.post";
pub const NOTIFICATION_CLEAR: &str = "notification.clear";
pub const NOTIFICATION_CLICKED: &str = "notification.clicked";
pub const NOTIFICATION_CAN_POST: &str = "notification.can_post";
pub const SECRET_SET: &str = "secret.set";
pub const SECRET_CHECK: &str = "secret.check";
pub const SECRET_DELETE: &str = "secret.delete";
pub const SETTINGS_GET: &str = "settings.get";
pub const SETTINGS_SET: &str = "settings.set";
pub const SETTINGS_CHANGED: &str = "settings.changed";
pub const FILE_FAILED: &str = "file.failed";
pub const FILE_CHECK: &str = "file.check";
pub const FILE_FIND: &str = "file.find";
pub const FILE_SEARCH_TEXT: &str = "file.search_text";
pub const FILE_TEXT_FOUND: &str = "file.text_found";
pub const FOLDER_UNDO: &str = "folder.undo";
pub const FOLDER_REDO: &str = "folder.redo";
pub const REPO_IDENTIFY: &str = "repo.identify";
pub const REPO_BRANCH: &str = "repo.branch";
pub const REPO_LIST: &str = "repo.list";
pub const REPO_FIRST_COMMIT: &str = "repo.first_commit";
pub const REPO_MAKE: &str = "repo.make";
pub const REPO_SETTINGS_LIST: &str = "repo_settings.list";
pub const REPO_SETTINGS_SET: &str = "repo_settings.set";
pub const SCRATCH_SAVE_AS: &str = "scratch.save_as";
pub const FILEVAULT_CHECK: &str = "filevault.check";
pub const DOCS_SEARCH: &str = "docs.search";
pub const CODE_SEARCH: &str = "code.search";
pub const INDEX_STATUS: &str = "index.status";
pub const INDEX_REBUILD: &str = "index.rebuild";
pub const INDEX_READ_AGAIN: &str = "index.read_again";
pub const INDEX_PROGRESS: &str = "index.progress";
pub const AGENT_LIST: &str = "agent.list";
pub const AGENT_FETCH: &str = "agent.fetch";
pub const AGENT_CHANGED: &str = "agent.changed";
pub const AGENT_FETCHING: &str = "agent.fetching";
pub const AGENT_STOP_FETCH: &str = "agent.stop_fetch";
pub const AGENT_REMOVE: &str = "agent.remove";
pub const AGENT_USED_BY: &str = "agent.used_by";
pub const AGENT_CATALOG: &str = "agent.catalog";
pub const AGENT_CATALOG_CHANGED: &str = "agent.catalog_changed";
pub const AGENT_LIST_CHANGED: &str = "agent.list_changed";
pub const SESSION_GET: &str = "session.get";
pub const SESSION_ADD_FOLDER: &str = "session.add_folder";
pub const SESSION_CHANGED: &str = "session.changed";
pub const SESSION_STATE: &str = "session.state";
pub const SESSION_STOP: &str = "session.stop";
pub const SESSION_SET_MODE: &str = "session.set_mode";
pub const SESSION_SET_MODEL: &str = "session.set_model";
pub const TASK_CHANGED: &str = "task.changed";
pub const TASK_CHANGE_PLAN: &str = "task.change_plan";
pub const TASK_START: &str = "task.start";
pub const TASK_GO_ON: &str = "task.go_on";
pub const TASK_ANSWER: &str = "task.answer";
pub const TASK_EXPLAIN: &str = "task.explain";
pub const TASK_BLANK: &str = "task.blank";
pub const TASK_PRETEST: &str = "task.pretest";
pub const TASK_TRACE: &str = "task.trace";
pub const TASK_TIME: &str = "task.time";
pub const TASK_DUE: &str = "task.due";
pub const TASK_RETRO: &str = "task.retro";
pub const TASK_CLOSE_COMPARE: &str = "task.close_compare";
pub const ERROR_ASK: &str = "error.ask";
pub const ARM_FILE_LIST: &str = "arm_file.list";
pub const ARM_FILE_SET_OFF: &str = "arm_file.set_off";
pub const ARM_FILE_CHANGED: &str = "arm_file.changed";
pub const DEFINITION_CREATE: &str = "definition.create";
pub const LOOP_LIST: &str = "loop.list";
pub const LOOP_READ: &str = "loop.read";
pub const LOOP_CHANGE: &str = "loop.change";
pub const LOOP_CHANGED: &str = "loop.changed";
pub const ARM_START: &str = "arm.start";
pub const ARM_PROMPT: &str = "arm.prompt";
pub const ARM_CANCEL: &str = "arm.cancel";
pub const ARM_STOP: &str = "arm.stop";
pub const ARM_START_AGAIN: &str = "arm.start_again";
pub const ARM_HISTORY: &str = "arm.history";
pub const ARM_ATTACH: &str = "arm.attach";
pub const ARM_CLI_STARTED: &str = "arm.cli_started";
pub const ARM_DETACH: &str = "arm.detach";
pub const ARM_STARTED: &str = "arm.started";
pub const ARM_UPDATE: &str = "arm.update";
pub const ARM_TURN_STARTED: &str = "arm.turn_started";
pub const ARM_TURN_ENDED: &str = "arm.turn_ended";
pub const ARM_FAILED: &str = "arm.failed";
pub const ARM_TURN_FAILED: &str = "arm.turn_failed";
pub const ARM_WAITS: &str = "arm.waits";
pub const ARM_PAUSED: &str = "arm.paused";
pub const ARM_RESUMED: &str = "arm.resumed";
pub const ARM_STOPPED: &str = "arm.stopped";
pub const ARM_MODE: &str = "arm.mode";
pub const ARM_MODEL: &str = "arm.model";
pub const ARM_USAGE: &str = "arm.usage";
pub const ACTIVITY_LIST: &str = "activity.list";
pub const ACTIVITY_CHANGED: &str = "activity.changed";
pub const LEARNER_AREA: &str = "learner.area";
pub const LEARNER_MAP: &str = "learner.map";
pub const LEARNER_REPOS: &str = "learner.repos";
pub const LEARNER_GRAPH: &str = "learner.graph";
pub const LEARNER_REPLAY: &str = "learner.replay";
pub const LEARNER_KNOW: &str = "learner.know";
pub const LEARNER_READ: &str = "learner.read";
pub const LEARNER_WROTE: &str = "learner.wrote";
pub const LEARNER_DEBT: &str = "learner.debt";
pub const LEARNER_CLEAR: &str = "learner.clear";
pub const LEARNER_REMINDER: &str = "learner.reminder";
pub const LEARNER_REMINDED: &str = "learner.reminded";
pub const LEARNER_STATE: &str = "learner.state";
pub const LEARNER_RESET: &str = "learner.reset";
pub const LEARNER_CHANGED: &str = "learner.changed";

pub const LEARNING_SUGGEST: &str = "learning.suggest";
pub const LEARNING_DISMISS: &str = "learning.dismiss";

pub const PROGRESS_MONTH: &str = "progress.month";
pub const PRACTICE_LIST: &str = "practice.list";
pub const PRACTICE_ANSWER: &str = "practice.answer";
pub const PRACTICE_OFFER: &str = "practice.offer";
pub const PRACTICE_QUICK_ITEM: &str = "practice.quick_item";
pub const PRACTICE_SKIP: &str = "practice.skip";
pub const PRACTICE_STOP_TEST: &str = "practice.stop_test";
pub const PRACTICE_SET_ASIDE: &str = "practice.set_aside";
pub const PRACTICE_SOURCE: &str = "practice.source";
pub const PRACTICE_OPEN_DRILL: &str = "practice.open_drill";
pub const PRACTICE_CHANGED: &str = "practice.changed";
pub const BOT_LIST: &str = "bot.list";
pub const BOT_SEND: &str = "bot.send";
pub const BOT_ALLOW_AND_RUN: &str = "bot.allow_and_run";
pub const BOT_ANSWER: &str = "bot.answer";
pub const BOT_SET_ON: &str = "bot.set_on";
pub const BOT_RUN: &str = "bot.run";
pub const BOT_STOP: &str = "bot.stop";
pub const BOT_RUNS: &str = "bot.runs";
pub const BOT_ADD: &str = "bot.add";
pub const BOT_SAVE: &str = "bot.save";
pub const BOT_SET_FACE: &str = "bot.set_face";
pub const BOT_DELETE: &str = "bot.delete";
pub const BOT_CHANGED: &str = "bot.changed";
pub const BOT_MEMORY_LIST: &str = "bot_memory.list";
pub const BOT_MEMORY_KEEP: &str = "bot_memory.keep";
pub const BOT_MEMORY_DROP: &str = "bot_memory.drop";
pub const BOT_MEMORY_CHANGE: &str = "bot_memory.change";
pub const BOT_MEMORY_FORGET: &str = "bot_memory.forget";
pub const BOT_MEMORY_UNDO: &str = "bot_memory.undo";
pub const SANDBOX_CHECK: &str = "sandbox.check";
pub const SCHEDULE_LIST: &str = "schedule.list";
pub const SCHEDULE_RUNS: &str = "schedule.runs";
pub const SCHEDULE_LOG: &str = "schedule.log";
pub const SCHEDULE_SAW_RUN: &str = "schedule.saw_run";
pub const SCHEDULE_RUN_NOW: &str = "schedule.run_now";
pub const SCHEDULE_STOP: &str = "schedule.stop";
pub const SCHEDULE_SET_ON: &str = "schedule.set_on";
pub const SCHEDULE_READ_CRON: &str = "schedule.read_cron";
pub const SCHEDULE_ADD: &str = "schedule.add";
pub const SCHEDULE_DELETE: &str = "schedule.delete";
pub const SCHEDULE_CHANGED: &str = "schedule.changed";
pub const SCHEDULE_OUTPUT: &str = "schedule.output";
pub const NOTE_LIST: &str = "note.list";
pub const NOTE_GET: &str = "note.get";
pub const NOTE_LIST_FILTERS: &str = "note.list_filters";
pub const NOTE_CREATE: &str = "note.create";
pub const NOTE_FIND_LINKS: &str = "note.find_links";
pub const NOTE_LINK: &str = "note.link";
pub const NOTE_DELETE: &str = "note.delete";
pub const NOTE_RESTORE: &str = "note.restore";
pub const NOTE_SAVE_ANSWER: &str = "note.save_answer";
pub const NOTE_CHANGED: &str = "note.changed";
pub const BUSINESS_KNOWLEDGE_LIST: &str = "business_knowledge.list";
pub const BUSINESS_KNOWLEDGE_FIND: &str = "business_knowledge.find";
pub const BUSINESS_KNOWLEDGE_KEEP: &str = "business_knowledge.keep";
pub const BUSINESS_KNOWLEDGE_TAKE_BACK: &str = "business_knowledge.take_back";
pub const USAGE_LOG_SUM: &str = "usage_log.sum";
pub const PERMISSION_ASKED: &str = "permission.asked";
pub const PERMISSION_ANSWER: &str = "permission.answer";
pub const PERMISSION_LIST: &str = "permission.list";
pub const PERMISSION_CLOSED: &str = "permission.closed";
pub const REPO_TRUST_GET: &str = "repo_trust.get";
pub const REPO_TRUST_GET_FILE: &str = "repo_trust.get_file";
pub const REPO_TRUST_SET: &str = "repo_trust.set";
pub const REPO_TRUST_ASKED: &str = "repo_trust.asked";
pub const REPO_TRUST_CHANGED: &str = "repo_trust.changed";
pub const PERMISSION_RULE_LIST: &str = "permission_rule.list";
pub const PERMISSION_RULE_ADD: &str = "permission_rule.add";
pub const PERMISSION_RULE_REMOVE: &str = "permission_rule.remove";
pub const MCP_SERVER_LIST: &str = "mcp_server.list";
pub const MCP_SERVER_ADD: &str = "mcp_server.add";
pub const MCP_SERVER_REMOVE: &str = "mcp_server.remove";
pub const MCP_SERVER_COPY: &str = "mcp_server.copy";
pub const MCP_SERVER_ADD_TO_AGENT: &str = "mcp_server.add_to_agent";
pub const MCP_SERVER_CHANGED: &str = "mcp_server.changed";
pub const MCP_SERVER_REPORT_SIGN_IN: &str = "mcp_server.report_sign_in";
pub const MCP_SERVER_SIGN_IN: &str = "mcp_server.sign_in";
pub const MCP_SERVER_RECONNECT: &str = "mcp_server.reconnect";
pub const MCP_SERVER_SIGN_IN_ASKED: &str = "mcp_server.sign_in_asked";
pub const MCP_SERVER_SIGNED_IN: &str = "mcp_server.signed_in";
pub const SESSION_RENAME: &str = "session.rename";
pub const SESSION_DELETE: &str = "session.delete";
pub const WORKTREE_WATCH: &str = "worktree.watch";
pub const DIFF_GET: &str = "diff.get";
pub const WORKTREE_CHANGED: &str = "worktree.changed";
pub const STORY_GET: &str = "story.get";
pub const STORY_CHANGED: &str = "story.changed";
pub const GHOST_PREDICTION_ASK: &str = "ghost_prediction.ask";
pub const LANGUAGE_SERVER_OPEN: &str = "language_server.open";
pub const LANGUAGE_SERVER_EDIT: &str = "language_server.edit";
pub const LANGUAGE_SERVER_SAVE: &str = "language_server.save";
pub const LANGUAGE_SERVER_CLOSE: &str = "language_server.close";
pub const LANGUAGE_SERVER_PLACES: &str = "language_server.places";
pub const LANGUAGE_SERVER_HOVER: &str = "language_server.hover";
pub const LANGUAGE_SERVER_SAME_SYMBOL: &str = "language_server.same_symbol";
pub const LANGUAGE_SERVER_SYMBOLS: &str = "language_server.symbols";
pub const LANGUAGE_SERVER_FIND_SYMBOLS: &str = "language_server.find_symbols";
pub const LANGUAGE_SERVER_COMPLETE: &str = "language_server.complete";
pub const LANGUAGE_SERVER_COMPLETION_DOCS: &str = "language_server.completion_docs";
pub const LANGUAGE_SERVER_SIGNATURE: &str = "language_server.signature";
pub const LANGUAGE_SERVER_FIXES: &str = "language_server.fixes";
pub const LANGUAGE_SERVER_CAN_RENAME: &str = "language_server.can_rename";
pub const LANGUAGE_SERVER_MAKE_EDITS: &str = "language_server.make_edits";
pub const LANGUAGE_SERVER_CALLS: &str = "language_server.calls";
pub const LANGUAGE_SERVER_HINTS: &str = "language_server.hints";
pub const LANGUAGE_SERVER_COLORS: &str = "language_server.colors";
pub const LANGUAGE_SERVER_CHOICES: &str = "language_server.choices";
pub const LANGUAGE_SERVER_CHOOSE: &str = "language_server.choose";
pub const LANGUAGE_SERVER_CHOICES_IN_A_REPO: &str = "language_server.choices_in_a_repo";
pub const LANGUAGE_SERVER_CHOOSE_IN_A_REPO: &str = "language_server.choose_in_a_repo";
pub const LANGUAGE_SERVER_START: &str = "language_server.start";
pub const LANGUAGE_SERVER_CHANGED: &str = "language_server.changed";
pub const LANGUAGE_SERVER_PROBLEMS: &str = "language_server.problems";
pub const LANGUAGE_SERVER_HINTS_CHANGED: &str = "language_server.hints_changed";
pub const LANGUAGE_SERVER_COLORS_CHANGED: &str = "language_server.colors_changed";
pub const GIT_HOST_CHECK: &str = "git_host.check";
pub const GIT_HOST_SET: &str = "git_host.set";
pub const PULL_REQUEST_GET: &str = "pull_request.get";
pub const PULL_REQUEST_CHECK_ENDED: &str = "pull_request.check_ended";
pub const PULL_REQUEST_EDIT: &str = "pull_request.edit";
pub const PULL_REQUEST_OPEN: &str = "pull_request.open";
pub const PULL_REQUEST_CHECK_SUMMARY: &str = "pull_request.check_summary";
pub const PULL_REQUEST_STOP_CHECK: &str = "pull_request.stop_check";
pub const PULL_REQUEST_KEEP_WORKTREE: &str = "pull_request.keep_worktree";
pub const PULL_REQUEST_DELETE_WORKTREE: &str = "pull_request.delete_worktree";
pub const PULL_REQUEST_READ: &str = "pull_request.read";
pub const PULL_REQUEST_READ_AGAIN: &str = "pull_request.read_again";
pub const PULL_REQUEST_SHOW_NEW_COMMITS: &str = "pull_request.show_new_commits";
pub const PULL_REQUEST_CHANGED: &str = "pull_request.changed";
pub const APP_CHECK_START: &str = "app_check.start";
pub const APP_CHECK_FINISH: &str = "app_check.finish";
pub const TERMINAL_OPEN: &str = "terminal.open";
pub const TERMINAL_LIST: &str = "terminal.list";
pub const TERMINAL_ATTACH: &str = "terminal.attach";
pub const TERMINAL_RESIZE: &str = "terminal.resize";
pub const TERMINAL_SET_COLORS: &str = "terminal.set_colors";
pub const TERMINAL_CLEAR: &str = "terminal.clear";
pub const TERMINAL_CLOSE: &str = "terminal.close";
pub const TERMINAL_CHANGED: &str = "terminal.changed";
pub const TERMINAL_EXITED: &str = "terminal.exited";

const TERMINAL_METHODS: &str = "terminal.";
const PULL_REQUEST_METHODS: &str = "pull_request.";
const FOLDER_METHODS: &str = "folder.";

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

pub fn is_about_pull_requests(method: &str) -> bool {
    method.starts_with(PULL_REQUEST_METHODS)
}

pub fn is_about_your_folder(method: &str) -> bool {
    method.starts_with(FOLDER_METHODS)
}

pub fn is_only_for_the_notifier(method: &str) -> bool {
    matches!(method, NOTIFICATION_LISTEN | NOTIFICATION_CLICKED)
}

pub fn is_only_for_the_app(method: &str) -> bool {
    method.starts_with(TERMINAL_METHODS)
        || is_about_your_folder(method)
        || matches!(
            method,
            REPO_MAKE
                | SCRATCH_SAVE_AS
                | PULL_REQUEST_EDIT
                | PULL_REQUEST_OPEN
                | PULL_REQUEST_CHECK_SUMMARY
                | PULL_REQUEST_READ
                | PULL_REQUEST_READ_AGAIN
                | PULL_REQUEST_SHOW_NEW_COMMITS
                | PULL_REQUEST_STOP_CHECK
                | PULL_REQUEST_KEEP_WORKTREE
                | PULL_REQUEST_DELETE_WORKTREE
                | BOT_SET_ON
                | BOT_ALLOW_AND_RUN
                | BOT_ADD
                | BOT_SAVE
                | BOT_SET_FACE
                | BOT_DELETE
                | BOT_MEMORY_CHANGE
                | BOT_MEMORY_FORGET
                | BOT_MEMORY_KEEP
                | BOT_MEMORY_DROP
                | BOT_MEMORY_UNDO
                | SCHEDULE_RUN_NOW
                | SCHEDULE_SAW_RUN
                | SCHEDULE_SET_ON
                | SCHEDULE_ADD
                | SCHEDULE_DELETE
        )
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
    fn only_the_app_edits_and_opens_pull_requests() {
        assert!(is_only_for_the_app(TERMINAL_OPEN));
        assert!(is_only_for_the_app(PULL_REQUEST_EDIT));
        assert!(is_only_for_the_app(PULL_REQUEST_OPEN));
        assert!(is_only_for_the_app(PULL_REQUEST_CHECK_SUMMARY));
        assert!(is_only_for_the_app(PULL_REQUEST_STOP_CHECK));
        assert!(is_only_for_the_app(PULL_REQUEST_READ));
        assert!(is_only_for_the_app(PULL_REQUEST_READ_AGAIN));
        assert!(is_only_for_the_app(PULL_REQUEST_SHOW_NEW_COMMITS));
        assert!(is_only_for_the_app(PULL_REQUEST_KEEP_WORKTREE));
        assert!(is_only_for_the_app(PULL_REQUEST_DELETE_WORKTREE));
        assert!(!is_only_for_the_app(PULL_REQUEST_GET));
        assert!(!is_only_for_the_app(PULL_REQUEST_CHECK_ENDED));
    }

    #[test]
    fn only_the_app_puts_files_back_in_your_folder() {
        assert!(is_only_for_the_app(FOLDER_UNDO));
        assert!(is_only_for_the_app(FOLDER_REDO));
        assert!(!is_only_for_the_app(FILE_CHECK));
    }

    #[test]
    fn only_the_app_makes_a_repo() {
        assert!(is_only_for_the_app(REPO_MAKE));
        assert!(!is_only_for_the_app(REPO_FIRST_COMMIT));
    }

    #[test]
    fn only_the_app_saves_a_scratch_folder_in_your_folders() {
        assert!(is_only_for_the_app(SCRATCH_SAVE_AS));
    }

    #[test]
    fn only_the_app_turns_a_bot_on() {
        assert!(is_only_for_the_app(BOT_SET_ON));
        assert!(is_only_for_the_app(BOT_ALLOW_AND_RUN));
        assert!(is_only_for_the_app(BOT_ADD));
        assert!(is_only_for_the_app(BOT_SAVE));
        assert!(is_only_for_the_app(BOT_SET_FACE));
        assert!(is_only_for_the_app(BOT_DELETE));
        assert!(is_only_for_the_app(BOT_MEMORY_CHANGE));
        assert!(is_only_for_the_app(BOT_MEMORY_FORGET));
        assert!(!is_only_for_the_app(BOT_SEND));
        assert!(is_only_for_the_app(BOT_MEMORY_KEEP));
        assert!(is_only_for_the_app(BOT_MEMORY_DROP));
        assert!(is_only_for_the_app(BOT_MEMORY_UNDO));
        assert!(!is_only_for_the_app(BOT_MEMORY_LIST));
        assert!(!is_only_for_the_app(BOT_RUN));
    }

    #[test]
    fn only_the_app_makes_a_script_run() {
        assert!(is_only_for_the_app(SCHEDULE_ADD));
        assert!(is_only_for_the_app(SCHEDULE_SET_ON));
        assert!(is_only_for_the_app(SCHEDULE_RUN_NOW));
        assert!(is_only_for_the_app(SCHEDULE_SAW_RUN));
        assert!(is_only_for_the_app(SCHEDULE_DELETE));
        assert!(!is_only_for_the_app(SCHEDULE_LIST));
        assert!(!is_only_for_the_app(SCHEDULE_STOP));
    }

    #[test]
    fn stable_core_leaves_out_the_m1_methods() {
        assert!(!is_stable_core(STOP_ALL));
        assert!(!is_stable_core(SESSION_OPEN));
        assert!(!is_stable_core(SESSION_LIST));
        assert!(!is_stable_core(APP_SHOW));
        assert!(!is_stable_core(SECRET_SET));
    }
}
