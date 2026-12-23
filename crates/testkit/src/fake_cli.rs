use std::collections::BTreeMap;
use std::env;
use std::fs::{self, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use serde::{Deserialize, Serialize};
use tempfile::TempDir;

pub const FIXTURES_VARIABLE: &str = "FAKE_CLI_FIXTURES";
pub const UNKNOWN_COMMAND: u8 = 99;
const CALL_LOG: &str = "calls.jsonl";
const PROGRAM: &str = "cli";
const TOKEN_PLACEHOLDER: &str = "{{token}}";
const LOGGED_PREFIXES: [&str; 5] = ["GH_", "GLAB_", "GIT_", "NO_COLOR", "PATH"];
const SECRET_SUFFIX: &str = "TOKEN";

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fixture {
    pub source: String,
    pub args: Vec<String>,
    #[serde(default)]
    pub headers: Vec<String>,
    #[serde(default)]
    pub stdout: String,
    #[serde(default)]
    pub stderr: String,
    #[serde(default)]
    pub exit: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Call {
    pub args: Vec<String>,
    pub stdin: String,
    pub folder: PathBuf,
    pub env: BTreeMap<String, String>,
}

pub struct FakeCli {
    folder: TempDir,
}

impl FakeCli {
    pub fn new(fake_cli: &Path, cli: &str, fixtures: &[&str]) -> FakeCli {
        FakeCli::with_token(fake_cli, cli, fixtures, "")
    }

    pub fn with_token(fake_cli: &Path, cli: &str, fixtures: &[&str], token: &str) -> FakeCli {
        FakeCli::with_changes(fake_cli, cli, fixtures, &[(TOKEN_PLACEHOLDER, token)])
    }

    pub fn with_changes(
        fake_cli: &Path,
        cli: &str,
        fixtures: &[&str],
        changes: &[(&str, &str)],
    ) -> FakeCli {
        let folder = tempfile::tempdir().expect("can't make a folder for the fake CLI");
        write_program(folder.path(), fake_cli);
        let fake = FakeCli { folder };
        for name in fixtures {
            fake.add(cli, name, changes);
        }
        fake
    }

    pub fn add(&self, cli: &str, name: &str, changes: &[(&str, &str)]) {
        let recorded = fs::read_to_string(fixture_path(cli, name))
            .unwrap_or_else(|error| panic!("can't read the {cli} fixture {name}: {error}"));
        let text = changes
            .iter()
            .fold(recorded, |text, (from, to)| text.replace(from, to));
        fs::write(self.fixture(name), text).unwrap();
    }

    pub fn remove(&self, name: &str) {
        fs::remove_file(self.fixture(name)).unwrap();
    }

    fn fixture(&self, name: &str) -> PathBuf {
        self.folder.path().join(format!("{name}.yaml"))
    }

    pub fn program(&self) -> PathBuf {
        self.folder.path().join(PROGRAM)
    }

    pub fn calls(&self) -> Vec<Call> {
        let log = fs::read_to_string(self.folder.path().join(CALL_LOG)).unwrap_or_default();
        log.lines()
            .map(|line| serde_json::from_str(line).expect("a line of the call log isn't a call"))
            .collect()
    }
}

pub fn fixture_folder(cli: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures")
        .join(cli)
}

fn fixture_path(cli: &str, name: &str) -> PathBuf {
    fixture_folder(cli).join(format!("{name}.yaml"))
}

fn write_program(folder: &Path, fake_cli: &Path) {
    let program = folder.join(PROGRAM);
    let script = format!(
        "#!/bin/sh\n{FIXTURES_VARIABLE}='{}' exec '{}' \"$@\"\n",
        folder.display(),
        fake_cli.display()
    );
    fs::write(&program, script).unwrap();
    fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
}

pub fn run() -> io::Result<ExitCode> {
    let folder = env::var_os(FIXTURES_VARIABLE)
        .map(PathBuf::from)
        .ok_or_else(|| io::Error::other(format!("set {FIXTURES_VARIABLE} first")))?;
    let args: Vec<String> = env::args().skip(1).collect();
    log_call(&folder, &args)?;
    match find(&folder, &args)? {
        Some(fixture) => answer(&fixture),
        None => {
            eprintln!("fake-cli: no fixture for {args:?}");
            Ok(ExitCode::from(UNKNOWN_COMMAND))
        }
    }
}

fn log_call(folder: &Path, args: &[String]) -> io::Result<()> {
    let mut stdin = String::new();
    io::stdin().read_to_string(&mut stdin)?;
    let call = Call {
        args: args.to_vec(),
        stdin,
        folder: env::current_dir()?,
        env: env::vars().filter(|(name, _)| is_logged(name)).collect(),
    };
    let mut log = OpenOptions::new()
        .create(true)
        .append(true)
        .open(folder.join(CALL_LOG))?;
    writeln!(log, "{}", serde_json::to_string(&call)?)
}

fn is_logged(name: &str) -> bool {
    LOGGED_PREFIXES
        .iter()
        .any(|prefix| name.starts_with(prefix))
        && !name.ends_with(SECRET_SUFFIX)
}

fn find(folder: &Path, args: &[String]) -> io::Result<Option<Fixture>> {
    for entry in fs::read_dir(folder)? {
        let path = entry?.path();
        if path
            .extension()
            .is_some_and(|extension| extension == "yaml")
        {
            let fixture = load(&path)?;
            if fixture.args == args {
                return Ok(Some(fixture));
            }
        }
    }
    Ok(None)
}

pub fn load(path: &Path) -> io::Result<Fixture> {
    serde_saphyr::from_str(&fs::read_to_string(path)?)
        .map_err(|error| io::Error::other(format!("can't parse {}: {error}", path.display())))
}

fn answer(fixture: &Fixture) -> io::Result<ExitCode> {
    let mut stdout = io::stdout().lock();
    if let Some((status_line, headers)) = fixture.headers.split_first() {
        writeln!(stdout, "{status_line}")?;
        for header in headers {
            write!(stdout, "{header}\r\n")?;
        }
        write!(stdout, "\r\n")?;
    }
    stdout.write_all(fixture.stdout.as_bytes())?;
    stdout.flush()?;
    eprint!("{}", fixture.stderr);
    Ok(ExitCode::from(fixture.exit))
}

#[cfg(test)]
mod tests {
    use super::*;

    const CLIS: [&str; 2] = ["gh", "glab"];

    fn fixtures(cli: &str) -> Vec<(String, Fixture)> {
        let mut found: Vec<(String, Fixture)> = fs::read_dir(fixture_folder(cli))
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| {
                path.extension()
                    .is_some_and(|extension| extension == "yaml")
            })
            .map(|path| {
                let name = path.file_stem().unwrap().to_string_lossy().into_owned();
                (name, load(&path).unwrap())
            })
            .collect();
        found.sort_by(|left, right| left.0.cmp(&right.0));
        found
    }

    #[test]
    fn every_fixture_says_where_it_comes_from() {
        for cli in CLIS {
            let fixtures = fixtures(cli);
            assert!(!fixtures.is_empty());
            for (name, fixture) in fixtures {
                assert!(fixture.source.starts_with(cli), "{cli}/{name}");
            }
        }
    }

    #[test]
    fn the_call_log_leaves_out_tokens() {
        assert!(is_logged("GH_PROMPT_DISABLED"));
        assert!(!is_logged("GH_TOKEN"));
        assert!(!is_logged("HOME"));
    }
}
