use std::os::unix::fs::symlink;

use tako_protocol::rule::{PermissionRuleChangeParams, RuleList, RuleScope};
use tako_protocol::trust::RepoTrust;

use super::*;

const SERVERS: &str =
    r#"{"mcpServers": {"linear": {"command": "npx", "env": {"TOKEN": "${keychain:linear}"}}}}"#;
const KEYCHAIN: &str = "This folder's files can't use Keychain values.";
const IGNORED_LINK: &str = "This link points outside the folder. tako ignores it.";

fn warnings(trust: &RepoTrust) -> Vec<&str> {
    let warnings = trust.items.iter().flat_map(|item| &item.warnings);
    warnings.map(String::as_str).collect()
}

#[test]
fn texts_about_a_plain_folders_config_say_folder() {
    let course = Course::new(WRITES);
    let folder = course.folder.path();
    let outside = tempfile::tempdir().unwrap();
    fs::create_dir(folder.join(".agents")).unwrap();
    fs::write(folder.join(".agents/mcp.json"), SERVERS).unwrap();
    symlink(outside.path(), folder.join(".tako")).unwrap();
    let arms = course.open();
    let app = &arms.app;

    let trust = app.get_repo_trust(folder).unwrap();
    assert_eq!(warnings(&trust), [KEYCHAIN, IGNORED_LINK]);

    let listed = app.list_mcp_servers(Some(&arms.session)).unwrap();
    let error = listed.servers[0].error.as_deref();
    assert_eq!(error, Some("Trust this folder to send its servers."));

    let checked = app.check_files(vec![folder.to_path_buf()]).unwrap();
    let messages: Vec<&str> = checked
        .errors
        .iter()
        .map(|error| error.message.as_str())
        .collect();
    let keychain = format!("linear: {KEYCHAIN} Move this server to `~/.tako/mcp.json`.");
    assert_eq!(messages, [IGNORED_LINK, &keychain]);

    let refused = rpc_error(app.add_permission_rule(&PermissionRuleChangeParams {
        scope: RuleScope::Repo,
        folder: Some(folder.to_path_buf()),
        list: RuleList::Allow,
        rule: "run(cargo check *)".to_string(),
    }));
    assert!(
        refused.message.contains(IGNORED_LINK),
        "{}",
        refused.message
    );
}
