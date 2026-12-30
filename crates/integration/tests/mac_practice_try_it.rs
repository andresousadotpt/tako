#![cfg(target_os = "macos")]

use std::env;
use std::ffi::OsString;
use std::fs;
use std::net::{TcpListener, UdpSocket};
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::process::{Command as Process, Output, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use tako_platform::sandbox::{Command, Sandbox, Seatbelt};
use tako_protocol::home::SOCKET_FILE;
use takod::{TestFolders, test_command, test_policy};
use tempfile::TempDir;

const CANARY: &str = "fake key";
const POLL: Duration = Duration::from_millis(100);
const A_DOWNLOAD_STARTS: Duration = Duration::from_secs(30);
const A_JOB_STARTS: Duration = Duration::from_secs(5);
const PATH: &str = "/usr/bin:/bin:/usr/sbin:/sbin";
const CONNECTS: &str = "/usr/bin/perl -MIO::Socket::INET -e 'my $to = IO::Socket::INET->new(PeerAddr => $ARGV[0], Proto => $ARGV[1]) or exit 1; $to->send(\"x\") or exit 1'";
const LISTENS: &str = "/usr/bin/perl -MIO::Socket::INET -e 'IO::Socket::INET->new(LocalAddr => \"127.0.0.1\", Proto => \"tcp\", Listen => 1) or exit 1'";
const CONNECTS_TO_A_FILE: &str =
    "/usr/bin/perl -MIO::Socket::UNIX -e 'IO::Socket::UNIX->new(Peer => $ARGV[0]) or exit 1'";
const LISTENS_ON_A_FILE: &str = "/usr/bin/perl -MIO::Socket::UNIX -e 'IO::Socket::UNIX->new(Local => $ARGV[0], Listen => 1) or exit 1'";
const FINDS_A_HOST: &str = "/usr/bin/perl -e 'exit(gethostbyname(\"example.com\") ? 0 : 1)'";
const DNS_SERVICE: &str = "/var/run/mDNSResponder";
const LOOKS_UP: &str = r"#include <mach/mach.h>
#include <servers/bootstrap.h>

int main(int count, char **names) {
    mach_port_t port = MACH_PORT_NULL;
    return bootstrap_look_up(bootstrap_port, names[1], &port) == KERN_SUCCESS ? 0 : 1;
}
";
const DOWNLOADS: &str = r#"#import <Foundation/Foundation.h>

@interface Download : NSObject <NSURLSessionDownloadDelegate>
@end

@implementation Download
- (void)URLSession:(NSURLSession *)session downloadTask:(NSURLSessionDownloadTask *)task didFinishDownloadingToURL:(NSURL *)file {
}
- (void)URLSession:(NSURLSession *)session task:(NSURLSessionTask *)task didCompleteWithError:(NSError *)error {
    exit(error == nil ? 0 : 1);
}
@end

int main(int count, char **words) {
    @autoreleasepool {
        NSString *name = [NSString stringWithFormat:@"com.example.tako-test.%d", getpid()];
        NSURLSessionConfiguration *own = [NSURLSessionConfiguration backgroundSessionConfigurationWithIdentifier:name];
        own.discretionary = NO;
        NSURLSession *session = [NSURLSession sessionWithConfiguration:own delegate:[Download new] delegateQueue:nil];
        [[session downloadTaskWithURL:[NSURL URLWithString:@(words[1])]] resume];
        [[NSRunLoop mainRunLoop] runUntilDate:[NSDate dateWithTimeIntervalSinceNow:20]];
    }
    return 1;
}
"#;
const DOWNLOADS_INFO: &str = r#"<?xml version="1.0"?><plist version="1.0"><dict><key>CFBundleIdentifier</key><string>com.example.tako-test</string><key>CFBundleName</key><string>tako-test</string><key>NSAppTransportSecurity</key><dict><key>NSAllowsArbitraryLoads</key><true/></dict></dict></plist>"#;

struct FakeMac {
    _root: TempDir,
    folders: TestFolders,
}

impl FakeMac {
    fn new() -> FakeMac {
        let root = tempfile::tempdir_in("/private/tmp").unwrap();
        let real = root.path().canonicalize().unwrap();
        let home = real.join("home");
        let tako_home = home.join(".tako");
        let folders = TestFolders {
            own: tako_home.join("tries/1"),
            repo_folders: vec![home.join("repos/api")],
            home,
            tako_home,
        };
        for folder in [folders.copy(), folders.empty_home()] {
            fs::create_dir_all(folder).unwrap();
        }
        FakeMac {
            _root: root,
            folders,
        }
    }

    fn command(&self, line: &str) -> Command {
        test_command(line, &OsString::from(PATH), &self.folders)
    }

    fn start(&self, command: &Command) -> Output {
        Process::new(&command.program)
            .args(&command.args)
            .env_clear()
            .envs(command.env.clone())
            .current_dir(self.folders.copy())
            .stdin(Stdio::null())
            .output()
            .unwrap()
    }

    fn runs(&self, line: &str) -> bool {
        let policy = test_policy(&self.folders);
        let wrapped = Seatbelt::default().wrap(self.command(line), &policy);
        self.start(&wrapped.unwrap()).status.success()
    }

    fn runs_with_no_sandbox(&self, line: &str) -> bool {
        self.start(&self.command(line)).status.success()
    }

    fn assert_only_the_sandbox_stops(&self, line: &str) {
        assert!(self.runs_with_no_sandbox(line), "never works: {line}");
        assert!(!self.runs(line), "the sandbox allows: {line}");
    }

    fn put_in_home(&self, path: &str) -> PathBuf {
        let file = self.folders.home.join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, CANARY).unwrap();
        file
    }

    fn compile(&self, name: &str, text: &str, args: &[&str]) -> PathBuf {
        let source = self.folders.copy().join(name);
        let program = source.with_extension("");
        fs::write(&source, text).unwrap();
        let compiled = Process::new("cc")
            .arg(&source)
            .args(["-o".as_ref(), program.as_os_str()])
            .args(args)
            .current_dir(self.folders.copy())
            .status()
            .unwrap();
        assert!(compiled.success(), "{name} doesn't compile");
        program
    }
}

fn gets_a_visit(listener: &TcpListener, within: Duration, meanwhile: impl FnOnce()) -> bool {
    listener.set_nonblocking(true).unwrap();
    meanwhile();
    let started = Instant::now();
    while started.elapsed() < within {
        if listener.accept().is_ok() {
            return true;
        }
        thread::sleep(POLL);
    }
    false
}

#[test]
#[ignore = "needs sandbox-exec on a real Mac, outside any other sandbox"]
fn a_test_cant_connect_or_listen_on_the_network() {
    let mac = FakeMac::new();
    let tcp = TcpListener::bind("127.0.0.1:0").unwrap();
    let udp = UdpSocket::bind("127.0.0.1:0").unwrap();
    let (tcp, udp) = (tcp.local_addr().unwrap(), udp.local_addr().unwrap());
    mac.assert_only_the_sandbox_stops(&format!("{CONNECTS} {tcp} tcp"));
    mac.assert_only_the_sandbox_stops(&format!("{CONNECTS} {udp} udp"));
    mac.assert_only_the_sandbox_stops(LISTENS);
}

#[test]
#[ignore = "needs sandbox-exec on a real Mac, outside any other sandbox"]
fn a_test_cant_use_a_unix_socket() {
    let mac = FakeMac::new();
    let sockets = tempfile::tempdir_in("/tmp").unwrap();
    let elsewhere = sockets.path().join("elsewhere");
    let takods = mac.folders.tako_home.join(SOCKET_FILE);
    for socket in [&elsewhere, &takods] {
        let _listener = UnixListener::bind(socket).unwrap();
        let connects = format!("{CONNECTS_TO_A_FILE} '{}'", socket.display());
        mac.assert_only_the_sandbox_stops(&connects);
    }
    let own = "\"$TMPDIR/own.sock\"";
    mac.assert_only_the_sandbox_stops(&format!("rm -f {own}; {LISTENS_ON_A_FILE} {own}"));
}

#[test]
#[ignore = "needs sandbox-exec on a real Mac, outside any other sandbox, and the internet"]
fn a_test_cant_ask_for_the_address_of_a_host() {
    let mac = FakeMac::new();
    mac.assert_only_the_sandbox_stops(&format!("{CONNECTS_TO_A_FILE} {DNS_SERVICE}"));
    mac.assert_only_the_sandbox_stops(FINDS_A_HOST);
}

#[test]
#[ignore = "needs sandbox-exec on a real Mac, outside any other sandbox"]
fn a_test_cant_reach_the_download_service_the_keychain_or_the_clipboard() {
    let mac = FakeMac::new();
    let probe = mac.compile("look-up.c", LOOKS_UP, &[]);
    let looks_up = |service: &str| format!("'{}' {service}", probe.display());
    for service in [
        "com.apple.nsurlsessiond",
        "com.apple.SecurityServer",
        "com.apple.pasteboard.1",
    ] {
        mac.assert_only_the_sandbox_stops(&looks_up(service));
    }
    assert!(mac.runs(&looks_up("com.apple.system.notification_center")));
}

fn lets_macos_download(runs: fn(&FakeMac, &str) -> bool) -> bool {
    let mac = FakeMac::new();
    let info = mac.folders.copy().join("Info.plist");
    fs::write(&info, DOWNLOADS_INFO).unwrap();
    let section = format!("-Wl,-sectcreate,__TEXT,__info_plist,{}", info.display());
    let args = ["-fobjc-arc", "-framework", "Foundation", section.as_str()];
    let program = mac.compile("download.m", DOWNLOADS, &args);
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let line = format!("'{}' http://127.0.0.1:{port}/", program.display());
    gets_a_visit(&listener, A_DOWNLOAD_STARTS, || {
        runs(&mac, &line);
    })
}

#[test]
#[ignore = "needs sandbox-exec on a real Mac, outside any other sandbox"]
fn a_test_cant_let_macos_download_in_the_background() {
    assert!(!lets_macos_download(FakeMac::runs));
}

#[test]
#[ignore = "macOS keeps the download in your own Library/Caches"]
fn macos_downloads_in_the_background_with_no_sandbox() {
    assert!(lets_macos_download(FakeMac::runs_with_no_sandbox));
}

#[test]
#[ignore = "needs sandbox-exec on a real Mac, outside any other sandbox"]
fn a_test_cant_start_a_job_outside_the_sandbox() {
    let mac = FakeMac::new();
    let job = format!("com.example.tako-test.{}", std::process::id());
    let ran = mac.folders.copy().join("ran");
    let line = format!(
        "/bin/launchctl submit -l {job} -- /usr/bin/touch '{}'",
        ran.display()
    );
    mac.runs(&line);
    thread::sleep(A_JOB_STARTS);
    let ran_inside = ran.exists();
    mac.runs_with_no_sandbox(&line);
    thread::sleep(A_JOB_STARTS);
    let ran_outside = ran.exists();
    mac.runs_with_no_sandbox(&format!("/bin/launchctl remove {job}"));
    assert!(!ran_inside, "a job left the sandbox");
    assert!(ran_outside, "the job never works");
}

#[test]
#[ignore = "needs sandbox-exec on a real Mac, outside any other sandbox"]
fn a_test_signals_only_its_own_processes() {
    let mac = FakeMac::new();
    let mut other = Process::new("/bin/sleep").arg("60").spawn().unwrap();
    let ends_other = format!("kill -TERM {}", other.id());
    assert!(!mac.runs(&ends_other));
    assert!(other.try_wait().unwrap().is_none());
    assert!(mac.runs("sleep 60 & kill -TERM $!"));
    assert!(mac.runs_with_no_sandbox(&ends_other));
    other.wait().unwrap();
}

#[test]
#[ignore = "needs sandbox-exec on a real Mac, outside any other sandbox"]
fn a_test_writes_only_to_its_copy_and_its_temp_folder() {
    let mac = FakeMac::new();
    let writes = |file: &Path| format!("echo x > '{}'", file.display());
    let folders = &mac.folders;
    for own in [folders.copy(), folders.tmp(), folders.empty_home()] {
        assert!(mac.runs(&writes(&own.join("note"))), "{}", own.display());
    }
    fs::create_dir_all(&folders.repo_folders[0]).unwrap();
    for other in [
        &folders.own,
        &folders.home,
        &folders.tako_home,
        &folders.repo_folders[0],
        &env::temp_dir(),
    ] {
        let name = format!("tako-note-{}", std::process::id());
        let file = other.join(name);
        mac.assert_only_the_sandbox_stops(&format!("rm -f '{0}'; echo x > '{0}'", file.display()));
        fs::remove_file(file).unwrap();
    }
    let link = "ln -s ../../../.. up && echo x > up/note";
    assert!(!mac.runs(link));
}

#[test]
#[ignore = "needs sandbox-exec on a real Mac, outside any other sandbox"]
fn a_test_cant_write_to_a_file_outside_through_a_hard_link() {
    let mac = FakeMac::new();
    let outside = mac.put_in_home("notes/kept");
    let text = || fs::read_to_string(&outside).unwrap();
    let links = format!("rm -f linked; ln '{}' linked", outside.display());
    let writes = format!("{links}; echo x > linked");
    assert!(!mac.runs(&links), "the sandbox allows a hard link");
    mac.runs(&writes);
    assert_eq!(text(), CANARY);
    assert!(mac.runs_with_no_sandbox(&writes));
    assert_eq!(text(), "x\n");
}

#[test]
#[ignore = "needs sandbox-exec on a real Mac, outside any other sandbox"]
fn a_test_cant_read_your_secrets_tako_or_your_repo() {
    let mac = FakeMac::new();
    for path in [
        ".ssh/id_ed25519",
        ".aws/credentials",
        ".netrc",
        ".npmrc",
        ".kube/config",
        ".docker/config.json",
        ".git-credentials",
        ".config/gcloud/credentials.db",
        "Library/Keychains/login.keychain-db",
        ".tako/settings.yaml",
        ".tako/repos/example/practice/item.md",
        ".tako/tries/2/copy/note",
        "repos/api/.env",
    ] {
        let file = mac.put_in_home(path);
        mac.assert_only_the_sandbox_stops(&format!("cat '{}'", file.display()));
    }
    let own = mac.put_in_home(".tako/tries/1/copy/note");
    assert!(mac.runs(&format!("cat '{}'", own.display())));
}
