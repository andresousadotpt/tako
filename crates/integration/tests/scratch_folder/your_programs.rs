use tako_integration::terminals::TerminalSetup;

use super::*;

#[test]
fn a_shell_in_a_scratch_folder_never_finds_the_repo_above() {
    let setup = TerminalSetup::with_shell(
        "/usr/bin/git rev-parse --show-toplevel > found 2>&1; echo \"$GIT_CEILING_DIRECTORIES\" > ceiling; exec /bin/cat",
    );
    git(setup.takod.home(), &["init", "--quiet"]);
    let app = setup.takod.connect_as(ClientKind::App);
    let opened = app.open_new_session(Vec::new(), None).unwrap();
    let folder = opened.scratch.unwrap();
    setup.try_to_open(&opened.session, &folder).unwrap();
    let started = Instant::now();
    let read = |name: &str| fs::read_to_string(folder.join(name)).unwrap_or_default();
    while !read("ceiling").ends_with('\n') {
        assert!(started.elapsed() < WAIT, "the shell wrote nothing");
        thread::sleep(Duration::from_millis(20));
    }
    assert!(read("found").contains("not a git repository"));
    let ceiling = fs::canonicalize(folder.parent().unwrap()).unwrap();
    assert_eq!(Path::new(read("ceiling").trim()), ceiling);
}

#[test]
fn an_arms_own_cli_opens_in_a_scratch_folder_that_was_made_again() {
    let agent = OneAgent::with_profile(
        Path::new(FAKE_AGENT),
        &format!("{LOADS}{NEW}{TURN}    - expect: session/close\n"),
        "attach: /bin/sh {session}\n",
    );
    let open = || {
        let arms = agent.open_with_config(&[], |config| {
            config.app_rule = takod::app_check::AppRule::ThisProcess;
        });
        let arm = start_and_end_the_turn(&arms);
        (arms, arm)
    };
    let (arms, arm) = open();
    let folder = folder_of(&agent, &arms.session);
    fs::remove_dir_all(&folder).unwrap();
    let cli = arms.takod.connect_as(ClientKind::Cli);
    let attached = cli.attach_arm(&arm).unwrap();
    assert_eq!(attached.folder, folder);
    let ceiling = fs::canonicalize(folder.parent().unwrap()).unwrap();
    let told = &attached.env["GIT_CEILING_DIRECTORIES"];
    assert_eq!(Path::new(told), ceiling);
}
