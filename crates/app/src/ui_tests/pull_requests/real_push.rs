use std::fs::{self, Permissions};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::rc::Rc;
use std::thread;
use std::time::{Duration, Instant};

use gpui::WindowHandle;
use tako_protocol::arm::ArmStartParams;
use tako_protocol::types::SessionId;
use tako_testkit::fake_agent::FakeAgentProfile;

use super::*;
use crate::pull_requests::merge_order::Chip;
use crate::real_takod::RealTakod;
use crate::workspace::{Selection, Workspace};

const LONGEST_WAIT: Duration = Duration::from_secs(60);
const AGENT: &str = r#"while IFS= read -r line; do
    id=${line#*'"id":"'}
    id=${id%%'"'*}
    case "$line" in
        *'"initialize"'*) result='{"protocolVersion":1,"agentCapabilities":{}}' ;;
        *'"session/new"'*)
            folder=${line#*'"cwd":"'}
            folder=${folder%%'"'*}
            result='{"sessionId":"one"}'
            ;;
        *'"session/prompt"'*)
            echo one > "$folder/client.rs"
            result='{"stopReason":"end_turn"}'
            ;;
        *) continue ;;
    esac
    printf '{"jsonrpc":"2.0","id":"%s","result":%s}\n' "$id" "$result"
done
"#;
const GH: &str = r#"PATH=/usr/bin:/bin
repo=api
number=12
case "$*" in *acme/web*) repo=web number=31 ;; esac
url="https://github.com/acme/$repo/pull/$number"
case "$1 $2" in
    "auth status")
        echo '{"hosts":{"github.com":[{"state":"success","active":true,"host":"github.com","login":"sam"}]}}'
        ;;
    "pr list") echo '[]' ;;
    "pr create")
        cat > "$FOLDER/$repo-body"
        echo "$url"
        ;;
    "pr edit")
        cat > "$FOLDER/$repo-links"
        echo "$url"
        ;;
    "api --include")
        printf 'HTTP/2.0 200 OK\n\r\n'
        printf '{"html_url":"%s","number":%s,"state":"open","title":"Retry","body":"Body","merged_at":null,"draft":false,"head":{"ref":"tako","sha":"9f2c4e1b"},"base":{"ref":"main","sha":"1a2b3c4d"},"merged":false}' "$url" "$number"
        ;;
    *) exit 99 ;;
esac
"#;

fn git(folder: &Path, args: &[&str]) -> String {
    let output = Command::new(tako_testkit::git_with_no_settings())
        .arg("-C")
        .arg(folder)
        .args(args)
        .output()
        .unwrap();
    assert!(output.status.success(), "git {args:?}: {output:?}");
    String::from_utf8(output.stdout).unwrap().trim().to_string()
}

fn program(path: PathBuf, script: &str) -> PathBuf {
    fs::write(&path, format!("#!/bin/sh\n{script}")).unwrap();
    fs::set_permissions(&path, Permissions::from_mode(0o755)).unwrap();
    path
}

struct Repo {
    folder: PathBuf,
    remote: PathBuf,
}

impl Repo {
    fn new(takod: &RealTakod, name: &str) -> Repo {
        let remote = takod.folder(&format!("{name}-remote"));
        git(&remote, &["init", "-q", "--bare", "-b", "main"]);
        let folder = takod.folder(name);
        git(&folder, &["init", "-q", "-b", "main"]);
        let ssh = "for command; do :; done; set -- $command; exec /usr/bin/git ${1#git-}";
        let ssh = format!("/bin/sh -c '{ssh} \"$0\"' {}", remote.display());
        for (name, value) in [
            ("user.name", "Example"),
            ("user.email", "example@example.com"),
            ("commit.gpgsign", "false"),
            ("core.sshCommand", ssh.as_str()),
            ("ssh.variant", "simple"),
        ] {
            git(&folder, &["config", name, value]);
        }
        git(&folder, &["commit", "-q", "--allow-empty", "-m", "First"]);
        let url = format!("git@github.com:acme/{name}.git");
        git(&folder, &["remote", "add", "origin", &url]);
        git(&folder, &["push", "-q", "origin", "main"]);
        git(&folder, &["remote", "set-head", "origin", "main"]);
        Repo { folder, remote }
    }

    fn pushed_files(&self) -> Vec<String> {
        let branches = git(&self.remote, &["branch", "--format=%(refname:short)"]);
        let pushed = branches.lines().filter(|branch| *branch != "main");
        pushed
            .flat_map(|branch| {
                let files = git(&self.remote, &["ls-tree", "--name-only", branch]);
                files.lines().map(str::to_string).collect::<Vec<_>>()
            })
            .collect()
    }
}

struct Shown {
    window: WindowHandle<Workspace>,
}

impl Shown {
    fn open(takod: &RealTakod, session: SessionId, cx: &mut TestAppContext) -> Shown {
        cx.executor().allow_parking();
        cx.update(|cx| shell::start(takod.connector(), Rc::new(|_| {}), cx));
        wait_until("the list of sessions", cx, |cx| {
            cx.update(|cx| shell::connection(cx).read(cx).sessions_loaded())
        });
        let window = cx.update(|cx| shell::window(cx)).unwrap();
        VisualTestContext::from_window(window.into(), cx)
            .simulate_resize(size(px(1_440.), px(900.)));
        window
            .update(cx, |workspace, _, cx| {
                workspace.select(Selection::Session(session), cx)
            })
            .unwrap();
        Shown { window }
    }

    fn click(&self, selector: &'static str, cx: &mut TestAppContext) {
        let window = self.window.into();
        wait_until(selector, cx, |cx| {
            let mut window = VisualTestContext::from_window(window, cx);
            window.debug_bounds(selector).is_some()
        });
        let mut window = VisualTestContext::from_window(window, cx);
        let bounds = window.debug_bounds(selector).unwrap();
        window.simulate_click(bounds.center(), gpui::Modifiers::none());
        cx.run_until_parked();
    }

    fn chips(&self, cx: &mut TestAppContext) -> Vec<Chip> {
        self.window
            .read_with(cx, |workspace, cx| {
                let pane = workspace.session_view().read(cx).side_pane().read(cx);
                pane.story().read(cx).chips().to_vec()
            })
            .unwrap()
    }
}

fn wait_until(
    what: &str,
    cx: &mut TestAppContext,
    mut is_done: impl FnMut(&mut TestAppContext) -> bool,
) {
    let started = Instant::now();
    loop {
        cx.executor().advance_clock(Duration::from_millis(100));
        cx.run_until_parked();
        if is_done(cx) {
            return;
        }
        assert!(started.elapsed() < LONGEST_WAIT, "{what} didn't happen");
        thread::sleep(Duration::from_millis(5));
    }
}

fn start_an_arm_in(repos: [&Repo; 2], takod: &RealTakod) -> SessionId {
    let client = takod.client();
    let folders = repos.map(|repo| repo.folder.clone()).to_vec();
    let session = client.open_session(folders).unwrap().session;
    for repo in repos {
        let params = ArmStartParams {
            session: session.clone(),
            repo: client.identify_repo(repo.folder.clone()).unwrap().repo,
            agent: "fake".to_string(),
            prompt: "Retry failed uploads".to_string(),
            worktree_of: None,
            model: None,
        };
        client.start_arm(&params).unwrap();
    }
    session
}

#[gpui::test]
fn a_real_takod_pushes_two_repos_and_links_their_pull_requests(cx: &mut TestAppContext) {
    let programs = tempfile::tempdir().unwrap();
    let log = programs.path().display();
    let gh = program(programs.path().join("gh"), &format!("FOLDER='{log}'\n{GH}"));
    let agent = program(programs.path().join("agent.sh"), AGENT);
    let takod = RealTakod::start_with(|home, config| {
        FakeAgentProfile::write(home, Path::new("/bin/sh"), &agent).unwrap();
        config.shipped_agents = Vec::new();
        config.git = tako_testkit::git_with_no_settings();
        config.gh = gh;
    });
    let api = Repo::new(&takod, "api");
    let web = Repo::new(&takod, "web");
    let session = start_an_arm_in([&api, &web], &takod);
    let shown = Shown::open(&takod, session, cx);

    shown.click("pr-summary-box", cx);
    cx.simulate_input(shown.window.into(), "Retry failed uploads");
    shown.click("open-prs", cx);
    assert!(api.pushed_files().is_empty() && web.pushed_files().is_empty());
    shown.click("push-and-open", cx);
    wait_until("the pull requests", cx, |cx| {
        let numbers: Vec<_> = shown.chips(cx).iter().map(|chip| chip.number).collect();
        numbers == [Some(12), Some(31)] && programs.path().join("web-links").exists()
    });

    assert_eq!(api.pushed_files(), ["client.rs"]);
    assert_eq!(web.pushed_files(), ["client.rs"]);
    let body = fs::read_to_string(programs.path().join("api-body")).unwrap();
    assert!(body.starts_with("Retry failed uploads"), "{body}");
    let links = fs::read_to_string(programs.path().join("api-links")).unwrap();
    assert!(
        links.contains("https://github.com/acme/web/pull/31"),
        "{links}"
    );
}
