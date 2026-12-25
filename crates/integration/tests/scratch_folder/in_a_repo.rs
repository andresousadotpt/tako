use super::*;

fn agent_in_a_repo() -> OneAgent {
    let agent = agent("");
    agent.write_script(&format!(
        "log_env: [GIT_CEILING_DIRECTORIES]\n{LOADS}{NEW}{WRITES}"
    ));
    let home = agent.home.path();
    git(home, &["init", "--quiet"]);
    fs::write(home.join(".gitignore"), "*\n!settings.yaml\n").unwrap();
    git(home, &["add", "--force", ".gitignore"]);
    git(home, &["commit", "--quiet", "-m", "First"]);
    git(
        home,
        &[
            "remote",
            "add",
            "origin",
            "https://example.com/acme/dotfiles",
        ],
    );
    agent
}

#[test]
fn an_arm_works_in_the_scratch_folder_when_tako_is_in_git() {
    let agent = agent_in_a_repo();
    let arms = agent.open_in(&[]);
    let folder = folder_of(&agent, &arms.session);
    let arm = start_and_end_the_turn(&arms);
    assert_eq!(fs::read(folder.join("notes.txt")).unwrap(), b"one");
    let listed = listed_arm(&arms, &arm);
    assert_eq!(listed.your_folder, Some(folder.clone()));
    assert!(listed.repo.is_a_folder());
    assert_eq!(info(&arms).mode, PermissionMode::AcceptEdits);
    let branches = git(agent.home.path(), &["branch", "--list"]);
    assert_eq!(branches.lines().count(), 1);
    assert!(!agent.home.path().join("worktrees").exists());
    let ceiling = fs::canonicalize(folder.parent().unwrap()).unwrap();
    let requests = agent.requests();
    let told = requests
        .iter()
        .find_map(|request| request["env"]["GIT_CEILING_DIRECTORIES"].as_str());
    assert_eq!(told.map(Path::new), Some(ceiling.as_path()));
}

#[test]
fn an_arm_outside_a_scratch_folder_gets_no_ceiling() {
    let agent = agent_in_a_repo();
    let arms = agent.open();
    start_and_end_the_turn(&arms);
    let requests = agent.requests();
    let mut told = requests.iter().filter(|request| {
        let ceiling = &request["env"]["GIT_CEILING_DIRECTORIES"];
        ceiling
            .as_str()
            .is_some_and(|ceiling| ceiling.contains("scratch"))
    });
    assert!(told.next().is_none());
}

#[test]
fn a_file_that_the_repo_above_ignores_is_found() {
    let agent = agent_in_a_repo();
    let arms = agent.open_in(&[]);
    start_and_end_the_turn(&arms);
    let found = arms
        .app
        .find_files(&tako_protocol::file::FileFindParams {
            session: arms.session.clone(),
            query: "notes".to_string(),
            limit: None,
        })
        .unwrap();
    assert_eq!(found.files[0].path, PathBuf::from("notes.txt"));
}
