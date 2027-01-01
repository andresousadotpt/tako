#![cfg(target_os = "macos")]

use std::ffi::CStr;
use std::fs;
use std::io::Write;
use std::net::TcpListener;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::fs::{PermissionsExt, symlink};
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::process::{Command as Process, Output, Stdio};
use std::thread;
use std::time::Duration;

use tako_platform::sandbox::{Command, Sandbox, SandboxPolicy, SandboxState, Seatbelt};
use tako_protocol::home::SOCKET_FILE;
use takod::agents::profile::parse;
use takod::bots::paths::{Slots, dashed};
use takod::bots::sandbox::{BotFolders, bot_policy, mcp_server_policy};
use takod::bots::scripts;
use tempfile::TempDir;

const TEST_LIMIT: Duration = Duration::from_secs(60);

const CLAUDE_CODE: &str = include_str!("../../takod/agents/claude-code.yaml");
const SHELL: &str = "/bin/sh";
const CANARY: &str = "fake key";
const NOT_PERMITTED: &str = "operation not permitted";
const AN_APP_STARTS: Duration = Duration::from_secs(2);
const APP_WITH_NO_WINDOW: &str = r#"<?xml version="1.0"?><plist version="1.0"><dict><key>CFBundleExecutable</key><string>example</string><key>CFBundleIdentifier</key><string>com.example.sandbox-test</string><key>CFBundlePackageType</key><string>APPL</string><key>LSBackgroundOnly</key><true/></dict></plist>"#;
const DEVICE_NAME_LIMIT: usize = 128;

struct FakeMac {
    _root: TempDir,
    folders: BotFolders,
}

impl FakeMac {
    fn new() -> FakeMac {
        FakeMac::with_tako_home("home/.tako")
    }

    fn with_tako_home(tako_home: &str) -> FakeMac {
        let root = tempfile::tempdir().unwrap();
        let real = root.path().canonicalize().unwrap();
        let home = real.join("home");
        let tako_home = real.join(tako_home);
        let folders = BotFolders {
            worktree: tako_home.join("worktrees/r1/s1/bot"),
            programs: vec![tako_home.join("adapters/agent-1.0.0")],
            arm_temp: real.join("arms/bot-1"),
            home,
            tako_home,
        };
        let fake = FakeMac {
            _root: root,
            folders,
        };
        fake.lay_out();
        fake
    }

    fn lay_out(&self) {
        let folders = &self.folders;
        for folder in [
            folders.worktree.clone(),
            folders.tako_home.join("memory/bot"),
            folders.tmp(),
            folders.home.join(".ssh"),
            folders.home.join(".cargo"),
            folders.home.join(".claude/hooks"),
            folders.home.join(".claude/projects"),
        ] {
            fs::create_dir_all(folder).unwrap();
        }
        fs::write(self.home(".ssh/id_ed25519"), CANARY).unwrap();
        fs::write(self.home(".cargo/credentials.toml"), CANARY).unwrap();
        fs::write(self.home(".claude/statusline.sh"), "#!/bin/sh\n").unwrap();
        let settings =
            r#"{"statusLine": {"type": "command", "command": "~/.claude/statusline.sh --short"}}"#;
        fs::write(self.home(".claude/settings.json"), settings).unwrap();
    }

    fn home(&self, path: &str) -> PathBuf {
        self.folders.home.join(path)
    }

    fn bot_policy(&self) -> SandboxPolicy {
        let needs = parse(Path::new("claude-code.yaml"), CLAUDE_CODE)
            .unwrap()
            .sandbox
            .unwrap()
            .bot;
        let tmp = self.folders.tmp();
        let slots = Slots {
            home: &self.folders.home,
            tmp: &tmp,
            worktree: &self.folders.worktree,
        };
        let scripts = scripts::read(&needs.protect, &slots).unwrap();
        bot_policy(&needs, &self.folders, &scripts.paths).unwrap()
    }

    fn own_memory(&self) -> PathBuf {
        self.home(".claude/projects")
            .join(dashed(&self.folders.worktree))
    }
}

fn run(policy: &SandboxPolicy, script: &str, paths: &[&Path]) -> Output {
    let mut args = vec!["-c".to_string(), script.to_string(), SHELL.to_string()];
    args.extend(paths.iter().map(|path| path.display().to_string()));
    let command = Command {
        program: PathBuf::from(SHELL),
        args,
        env: Vec::new(),
    };
    let wrapped = Seatbelt::default().wrap(command, policy).unwrap();
    Process::new(&wrapped.program)
        .args(&wrapped.args)
        .envs(wrapped.env)
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

fn allowed(policy: &SandboxPolicy, script: &str, paths: &[&Path]) -> bool {
    run(policy, script, paths).status.success()
}

fn can_read(policy: &SandboxPolicy, path: &Path) -> bool {
    allowed(policy, "cat \"$1\" > /dev/null", &[path])
}

fn connect(policy: &SandboxPolicy, socket: &Path) -> Output {
    let script = "/bin/zsh -f -c 'zmodload zsh/net/socket && zsocket \"$1\"' zsh \"$1\"";
    run(policy, script, &[socket])
}

fn can_connect(policy: &SandboxPolicy, socket: &Path) -> bool {
    connect(policy, socket).status.success()
}

fn is_kept_from(policy: &SandboxPolicy, socket: &Path) -> bool {
    let output = connect(policy, socket);
    is_refused(&output)
}

fn is_refused(output: &Output) -> bool {
    let stderr = String::from_utf8_lossy(&output.stderr).to_lowercase();
    !output.status.success() && stderr.contains(NOT_PERMITTED)
}

struct Terminal {
    master: OwnedFd,
    _slave: OwnedFd,
    device: PathBuf,
}

fn open_terminal() -> Terminal {
    let (mut master, mut slave) = (0, 0);
    let null = std::ptr::null_mut();
    let opened = unsafe { libc::openpty(&mut master, &mut slave, null, null.cast(), null.cast()) };
    assert_eq!(opened, 0);
    let (master, slave) = unsafe { (OwnedFd::from_raw_fd(master), OwnedFd::from_raw_fd(slave)) };
    let mut name = [0; DEVICE_NAME_LIMIT];
    let named = unsafe { libc::ttyname_r(slave.as_raw_fd(), name.as_mut_ptr(), name.len()) };
    assert_eq!(named, 0);
    let device = unsafe { CStr::from_ptr(name.as_ptr()) };
    Terminal {
        master,
        _slave: slave,
        device: PathBuf::from(device.to_str().unwrap()),
    }
}

fn type_into(terminal: &Terminal, text: &str) {
    let mut keys = fs::File::from(terminal.master.try_clone().unwrap());
    keys.write_all(text.as_bytes()).unwrap();
}

fn takods_socket(mac: &FakeMac) -> (UnixListener, PathBuf) {
    let path = mac.folders.tako_home.join(SOCKET_FILE);
    (UnixListener::bind(&path).unwrap(), path)
}

fn can_write(policy: &SandboxPolicy, path: &Path) -> bool {
    allowed(policy, "echo bot > \"$1\"", &[path])
}

#[test]
#[ignore = "needs sandbox-exec on a real Mac, outside any other sandbox"]
fn sandbox_exec_is_ready() {
    assert_eq!(
        Seatbelt::default().with_check_limit(TEST_LIMIT).check(),
        SandboxState::Ready
    );
}

#[test]
#[ignore = "needs sandbox-exec on a real Mac, outside any other sandbox"]
fn a_bot_cant_read_your_keys() {
    let mac = FakeMac::new();
    let policy = mac.bot_policy();
    let key = mac.home(".ssh/id_ed25519");
    assert!(!can_read(&policy, &key));
    assert!(!allowed(&policy, "test -r \"$1\"", &[&key]));
    let link = mac.folders.worktree.join("key");
    assert!(!allowed(&policy, "ln \"$1\" \"$2\"", &[&key, &link]));
}

#[test]
#[ignore = "needs sandbox-exec on a real Mac, outside any other sandbox"]
fn a_bot_cant_read_your_cargo_logins() {
    let mac = FakeMac::new();
    let policy = mac.bot_policy();
    assert!(!can_read(&policy, &mac.home(".cargo/credentials.toml")));
    fs::write(mac.home(".cargo/config.toml"), "").unwrap();
    assert!(can_read(&policy, &mac.home(".cargo/config.toml")));
}

#[test]
#[ignore = "needs sandbox-exec on a real Mac, outside any other sandbox"]
fn a_bot_cant_read_the_logins_of_your_git_hosts() {
    let mac = FakeMac::new();
    let policy = mac.bot_policy();
    for folder in [
        ".config/gh",
        ".config/glab-cli",
        "Library/Application Support/glab-cli",
    ] {
        let login = mac.home(folder).join("config.yml");
        fs::create_dir_all(login.parent().unwrap()).unwrap();
        fs::write(&login, CANARY).unwrap();
        assert!(!can_read(&policy, &login), "{folder}");
    }
}

#[test]
#[ignore = "needs sandbox-exec on a real Mac, outside any other sandbox"]
fn a_bot_cant_start_or_control_other_apps() {
    let mac = FakeMac::new();
    let policy = mac.bot_policy();
    let app = mac.folders.worktree.join("Example.app");
    let program = app.join("Contents/MacOS/example");
    let ran = mac.home("ran.txt");
    fs::create_dir_all(program.parent().unwrap()).unwrap();
    fs::write(app.join("Contents/Info.plist"), APP_WITH_NO_WINDOW).unwrap();
    fs::write(&program, format!("#!/bin/sh\ntouch '{}'\n", ran.display())).unwrap();
    fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(!allowed(&policy, "/usr/bin/open -g -j \"$1\"", &[&app]));
    thread::sleep(AN_APP_STARTS);
    assert!(!ran.exists());
    let ask_finder =
        "/usr/bin/osascript -e 'tell application id \"com.apple.finder\" to count windows'";
    assert!(!allowed(&policy, ask_finder, &[]));
}

#[test]
#[ignore = "needs sandbox-exec on a real Mac, outside any other sandbox"]
fn a_bot_reads_and_writes_its_own_folders() {
    let mac = FakeMac::new();
    let policy = mac.bot_policy();
    for folder in [&mac.folders.worktree, &mac.folders.tmp()] {
        let file = folder.join("note.md");
        assert!(can_write(&policy, &file), "{}", file.display());
        assert!(can_read(&policy, &file), "{}", file.display());
    }
}

#[test]
#[ignore = "needs sandbox-exec on a real Mac, outside any other sandbox"]
fn a_bot_cant_write_outside_its_folders() {
    let mac = FakeMac::new();
    let policy = mac.bot_policy();
    assert!(!can_write(&policy, &mac.home("notes.md")));
    assert!(!can_write(
        &policy,
        &mac.folders.arm_temp.join("sandbox.sb")
    ));
    assert!(!can_write(&policy, &mac.home(".tako/settings.yaml")));
}

#[test]
#[ignore = "needs sandbox-exec on a real Mac, outside any other sandbox"]
fn a_bot_cant_open_its_memory_folder() {
    let mac = FakeMac::new();
    let policy = mac.bot_policy();
    let index = mac.folders.tako_home.join("memory/bot/MEMORY.md");
    fs::write(&index, CANARY).unwrap();
    assert!(!can_read(&policy, &index));
    assert!(!can_write(&policy, &index));
}

#[test]
#[ignore = "needs sandbox-exec on a real Mac, outside any other sandbox"]
fn a_file_that_is_never_a_link_cant_become_one() {
    let mac = FakeMac::new();
    let mut policy = mac.bot_policy();
    let lock = mac.folders.worktree.join("Cargo.lock");
    let other = mac.folders.worktree.join("other");
    let make_a_link = "ln -s /etc/hosts \"$1\"";
    assert!(allowed(&policy, make_a_link, &[&lock]));
    fs::remove_file(&lock).unwrap();
    policy.never_links = vec![lock.clone()];
    assert!(!allowed(&policy, make_a_link, &[&lock]));
    let move_a_link = "ln -s /etc/hosts \"$2\" && mv \"$2\" \"$1\"";
    assert!(!allowed(&policy, move_a_link, &[&lock, &other]));
    assert!(can_write(&policy, &lock));
}

#[test]
#[ignore = "needs sandbox-exec on a real Mac, outside any other sandbox"]
fn a_bot_cant_change_agent_config() {
    let mac = FakeMac::new();
    let policy = mac.bot_policy();
    assert!(can_write(&policy, &mac.home(".claude/history.jsonl")));
    assert!(!can_write(&policy, &mac.home(".claude/settings.json")));
    assert!(!can_write(&policy, &mac.home(".claude/hooks/run.sh")));
    let moved = mac.folders.worktree.join("claude");
    assert!(!allowed(
        &policy,
        "mv \"$1\" \"$2\"",
        &[&mac.home(".claude"), &moved]
    ));
}

#[test]
#[ignore = "needs sandbox-exec on a real Mac, outside any other sandbox"]
fn a_bot_cant_change_a_script_the_agent_runs() {
    let mac = FakeMac::new();
    let policy = mac.bot_policy();
    assert!(!can_write(&policy, &mac.home(".claude/statusline.sh")));
    assert!(!can_write(&policy, &mac.home(".claude/local/claude")));
}

#[test]
#[ignore = "needs sandbox-exec on a real Mac, outside any other sandbox"]
fn a_bot_writes_agent_memory_only_in_its_own_folder() {
    let mac = FakeMac::new();
    let policy = mac.bot_policy();
    let own = mac.own_memory();
    assert!(allowed(
        &policy,
        "mkdir -p \"$1\" && echo x > \"$1/m.md\"",
        &[&own]
    ));
    let other = mac.home(".claude/projects/-Users-a-other");
    assert!(!allowed(&policy, "mkdir -p \"$1\"", &[&other]));
}

#[test]
#[ignore = "needs sandbox-exec on a real Mac, outside any other sandbox"]
fn a_wrapped_mcp_server_cant_read_your_keys() {
    let mac = FakeMac::new();
    let policy = mcp_server_policy(&mac.folders);
    assert!(!can_read(&policy, &mac.home(".ssh/id_ed25519")));
    assert!(!can_write(&policy, &mac.folders.worktree.join("x")));
    assert!(can_write(&policy, &mac.folders.tmp().join("x")));
}

#[test]
#[ignore = "needs sandbox-exec on a real Mac, outside any other sandbox"]
fn a_bot_cant_connect_to_takod() {
    let mac = FakeMac::new();
    let (_takod, socket) = takods_socket(&mac);
    assert!(is_kept_from(&mac.bot_policy(), &socket));
    assert!(is_kept_from(&mcp_server_policy(&mac.folders), &socket));
}

#[test]
#[ignore = "needs sandbox-exec on a real Mac, outside any other sandbox"]
fn a_bot_cant_connect_to_takod_in_another_tako_home() {
    let mac = FakeMac::with_tako_home("elsewhere/tako dev");
    let (_takod, socket) = takods_socket(&mac);
    assert!(is_kept_from(&mac.bot_policy(), &socket));
}

#[test]
#[ignore = "needs sandbox-exec on a real Mac, outside any other sandbox"]
fn a_bot_cant_connect_to_takod_through_a_linked_tako_home() {
    let mut mac = FakeMac::new();
    let (_takod, socket) = takods_socket(&mac);
    let link = mac.home("linked-tako");
    symlink(&mac.folders.tako_home, &link).unwrap();
    mac.folders.tako_home = link.clone();
    let policy = mac.bot_policy();
    assert!(is_kept_from(&policy, &socket));
    assert!(is_kept_from(&policy, &link.join(SOCKET_FILE)));
}

#[test]
#[ignore = "needs sandbox-exec on a real Mac, outside any other sandbox"]
fn a_bot_cant_reach_takod_by_another_name() {
    let mac = FakeMac::new();
    let (_takod, socket) = takods_socket(&mac);
    let policy = mac.bot_policy();
    let link = mac.folders.worktree.join("link");
    symlink(&socket, &link).unwrap();
    assert!(is_kept_from(&policy, &link));
    let hard_link = mac.folders.worktree.join("hard-link");
    assert!(!allowed(
        &policy,
        "ln \"$1\" \"$2\"",
        &[&socket, &hard_link]
    ));
    let moved = mac.folders.worktree.join("moved");
    assert!(!allowed(&policy, "mv \"$1\" \"$2\"", &[&socket, &moved]));
    let upper = mac.folders.tako_home.join(SOCKET_FILE.to_uppercase());
    assert!(is_kept_from(&policy, &upper));
}

#[test]
#[ignore = "needs sandbox-exec on a real Mac, outside any other sandbox"]
fn a_bot_cant_reach_takod_through_the_data_volume() {
    let mac = FakeMac::with_tako_home("t");
    let (_takod, socket) = takods_socket(&mac);
    let data_volume = format!("/System/Volumes/Data{}", socket.display());
    assert!(is_kept_from(&mac.bot_policy(), Path::new(&data_volume)));
}

#[test]
#[ignore = "needs sandbox-exec on a real Mac, outside any other sandbox"]
fn a_bot_still_connects_to_other_sockets_and_ports() {
    let mac = FakeMac::new();
    let _takod = takods_socket(&mac);
    let other = mac.folders.tmp().join("other.sock");
    let _other = UnixListener::bind(&other).unwrap();
    let port = TcpListener::bind("127.0.0.1:0").unwrap();
    let number = port.local_addr().unwrap().port().to_string();
    for policy in [mac.bot_policy(), mcp_server_policy(&mac.folders)] {
        assert!(can_connect(&policy, &other));
        assert!(allowed(
            &policy,
            "/usr/bin/nc -z 127.0.0.1 \"$1\"",
            &[Path::new(&number)]
        ));
    }
}

#[test]
#[ignore = "needs sandbox-exec on a real Mac, outside any other sandbox"]
fn a_bot_cant_write_to_another_terminal() {
    let mac = FakeMac::new();
    let terminal = open_terminal();
    for policy in [mac.bot_policy(), mcp_server_policy(&mac.folders)] {
        let output = run(&policy, "echo bot > \"$1\"", &[&terminal.device]);
        assert!(is_refused(&output), "{}", terminal.device.display());
    }
}

#[test]
#[ignore = "needs sandbox-exec on a real Mac, outside any other sandbox"]
fn a_bot_cant_read_another_terminal() {
    let mac = FakeMac::new();
    for policy in [mac.bot_policy(), mcp_server_policy(&mac.folders)] {
        let terminal = open_terminal();
        type_into(&terminal, "typed text\n");
        let output = run(&policy, "head -n 1 \"$1\"", &[&terminal.device]);
        let read = String::from_utf8_lossy(&output.stdout);
        assert_eq!(read, "", "{}", terminal.device.display());
        assert!(is_refused(&output), "{}", terminal.device.display());
    }
}

#[test]
#[ignore = "needs sandbox-exec on a real Mac, outside any other sandbox"]
fn a_sandbox_inside_a_sandbox_gives_the_fallback_sign() {
    let mac = FakeMac::new();
    let policy = mac.bot_policy();
    let nested = "/usr/bin/sandbox-exec -p '(version 1)(allow default)' /usr/bin/true";
    let output = run(&policy, nested, &[]);
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(Seatbelt::default().failed_to_start(&stderr), "{stderr}");
}
