use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

use serde_json::Value;
use tako_integration::your_programs::on_your_path;
use tako_protocol::git_host::HostType;

const LONGEST_WAIT: Duration = Duration::from_secs(180);
const NO_KNOWN_VALUES: [&str; 0] = [];
const POLL: Duration = Duration::from_secs(3);
const PRINTS_REQUESTS: [&str; 5] = [
    "DEBUG",
    "GH_DEBUG",
    "GLAB_DEBUG",
    "GLAB_DEBUG_HTTP",
    "GIT_TRACE_CURL",
];

pub trait RealHost {
    fn host_type(&self) -> HostType;
    fn name(&self) -> &'static str;
    fn create(&self, name: &str) -> String;
    fn fork(&self, repo: &str, name: &str) -> String;
    fn all_open(&self, repo: &str) -> Result<Vec<u64>, String>;
    fn merge(&self, repo: &str, number: u64, commit: &str);
    fn close(&self, repo: &str, number: u64) -> Result<(), String>;
    fn remove(&self, repo: &str) -> Result<String, String>;

    fn cli(&self) -> PathBuf {
        on_your_path(self.host_type().cli().unwrap())
    }

    fn try_run(&self, args: &[&str]) -> Result<String, String> {
        let mut command = Command::new(self.cli());
        for name in PRINTS_REQUESTS {
            command.env_remove(name);
        }
        let output = command
            .args(args)
            .current_dir("/")
            .env("GH_HOST", self.name())
            .env("GH_PROMPT_DISABLED", "1")
            .env("GLAB_NO_PROMPT", "true")
            .env("NO_COLOR", "1")
            .stdin(Stdio::null())
            .output()
            .map_err(|error| error.to_string())?;
        let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).trim().to_string();
        if output.status.success() {
            return Ok(text(&output.stdout));
        }
        let printed = format!("{}\n{}", text(&output.stderr), text(&output.stdout));
        Err(tako_redact::redact(&printed, &NO_KNOWN_VALUES))
    }

    fn run(&self, args: &[&str]) -> String {
        self.try_run(args)
            .unwrap_or_else(|error| panic!("{args:?} failed: {error}"))
    }

    fn page(&self, repo: &str) -> String {
        format!("https://{}/{repo}", self.name())
    }
}

pub fn numbers(listed: &str, field: &str) -> Result<Vec<u64>, String> {
    let listed: Option<Vec<Value>> =
        serde_json::from_str(listed).map_err(|error| error.to_string())?;
    let listed = listed.unwrap_or_default();
    Ok(listed
        .iter()
        .filter_map(|one| one[field].as_u64())
        .collect())
}

pub fn wait_until(what: &str, is_so: impl Fn() -> bool) {
    let started = Instant::now();
    while !is_so() {
        assert!(started.elapsed() < LONGEST_WAIT, "never: {what}");
        sleep(POLL);
    }
}
