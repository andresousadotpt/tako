use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::download::{Download, stays_inside};
use super::version;

pub const REGISTRY_URL: &str =
    "https://cdn.agentclientprotocol.com/registry/v1/latest/registry.json";
const THIS_MAC: &str = "darwin-aarch64";
const LONGEST_TEXT: usize = 80;
const SHA256_LENGTH: usize = 64;
const YOURS_ALONE: [&str; 4] = ["PATH", "HOME", "SHELL", "NODE_OPTIONS"];
const YOURS_ALONE_STARTS: [&str; 4] = ["GIT_", "DYLD_", "LD_", "TAKO_"];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListedAgent {
    pub name: String,
    pub shown_name: String,
    pub version: String,
    pub maker: Option<String>,
    pub license: Option<String>,
    pub page: Option<String>,
    pub get: Get,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Get {
    Archive {
        download: Download,
        run: RunWith,
    },
    Npm {
        package: String,
        version: String,
        run: RunWith,
    },
    Nothing {
        why: String,
    },
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunWith {
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default)]
    pub env: BTreeMap<String, String>,
}

#[derive(Debug, Deserialize)]
struct RegistryFile {
    agents: Vec<Value>,
}

#[derive(Debug, Deserialize)]
struct Entry {
    id: String,
    name: String,
    version: String,
    #[serde(default)]
    authors: Vec<String>,
    license: Option<String>,
    website: Option<String>,
    repository: Option<String>,
    distribution: Distribution,
}

#[derive(Debug, Deserialize)]
struct Distribution {
    npx: Option<Npx>,
    binary: Option<BTreeMap<String, Binary>>,
    uvx: Option<Value>,
}

#[derive(Debug, Deserialize)]
struct Npx {
    package: String,
    #[serde(flatten)]
    run: RunWith,
}

#[derive(Debug, Deserialize)]
struct Binary {
    archive: String,
    cmd: String,
    sha256: Option<String>,
    #[serde(flatten)]
    run: RunWith,
}

pub fn parse(text: &str) -> Result<Vec<ListedAgent>, serde_json::Error> {
    let file: RegistryFile = serde_json::from_str(text)?;
    let mut agents: Vec<ListedAgent> = file.agents.into_iter().filter_map(listed).collect();
    agents.sort_by_key(|agent| agent.shown_name.to_lowercase());
    agents.dedup_by(|one, other| one.name == other.name);
    Ok(agents)
}

fn listed(entry: Value) -> Option<ListedAgent> {
    let entry: Entry = serde_json::from_value(entry)
        .inspect_err(
            |error| tracing::warn!(%error, "the ACP registry has an agent tako can't read"),
        )
        .ok()?;
    let agent = ListedAgent {
        shown_name: one_line(&entry.name),
        maker: entry.authors.first().map(|author| maker(author)),
        license: entry.license.as_deref().map(one_line),
        page: [entry.website, entry.repository]
            .into_iter()
            .flatten()
            .find(|page| is_https(page)),
        get: get(entry.distribution),
        name: entry.id,
        version: entry.version,
    };
    let is_safe = agent.is_safe();
    if !is_safe {
        tracing::warn!(agent = ?agent.name, "the ACP registry has an agent with an unsafe value");
    }
    is_safe.then_some(agent)
}

fn get(from: Distribution) -> Get {
    let for_this_mac = from
        .binary
        .and_then(|mut binaries| binaries.remove(THIS_MAC));
    let npm = from.npx.and_then(|npx| {
        let (package, version) = npx.package.rsplit_once('@')?;
        Some(Get::Npm {
            package: package.to_string(),
            version: version.to_string(),
            run: npx.run,
        })
    });
    match (for_this_mac, npm) {
        (
            Some(Binary {
                archive,
                cmd,
                sha256: Some(sha256),
                run,
            }),
            _,
        ) => Get::Archive {
            download: Download {
                url: archive,
                sha256: sha256.to_lowercase(),
                program: PathBuf::from(cmd.trim_start_matches("./")),
            },
            run,
        },
        (_, Some(npm)) => npm,
        (Some(_), None) => nothing("No checksum: tako can't check it"),
        (None, None) if from.uvx.is_some() => nothing("Needs Python: tako can't install it"),
        (None, None) => nothing("Not for this Mac"),
    }
}

fn nothing(why: &str) -> Get {
    Get::Nothing {
        why: why.to_string(),
    }
}

impl ListedAgent {
    pub fn is_safe(&self) -> bool {
        is_a_name(&self.name)
            && is_a_version(&self.version)
            && !self.shown_name.is_empty()
            && self.get.is_safe()
    }

    pub fn is_newer_than(&self, installed: &ListedAgent) -> bool {
        version::is_older(&installed.version, &self.version)
    }
}

impl Get {
    pub fn is_something(&self) -> bool {
        !matches!(self, Get::Nothing { .. })
    }

    fn is_safe(&self) -> bool {
        match self {
            Get::Archive { download, run } => download.is_safe() && run.is_safe(),
            Get::Npm {
                package,
                version,
                run,
            } => is_a_package(package) && is_a_version(version) && run.is_safe(),
            Get::Nothing { .. } => true,
        }
    }
}

impl Download {
    pub fn is_safe(&self) -> bool {
        is_https(&self.url)
            && self.sha256.len() == SHA256_LENGTH
            && self.sha256.bytes().all(|byte| byte.is_ascii_hexdigit())
            && !self.program.as_os_str().is_empty()
            && stays_inside(&self.program)
    }
}

impl RunWith {
    fn is_safe(&self) -> bool {
        self.env.keys().all(|name| {
            !YOURS_ALONE.contains(&name.as_str())
                && !YOURS_ALONE_STARTS
                    .iter()
                    .any(|start| name.starts_with(start))
        })
    }
}

fn is_https(url: &str) -> bool {
    url::Url::parse(url).is_ok_and(|url| url.scheme() == "https" && url.host_str().is_some())
}

fn is_a_name(name: &str) -> bool {
    is_made_of(name, |byte| {
        byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-'
    })
}

fn is_a_version(version: &str) -> bool {
    version.starts_with(|first: char| first.is_ascii_digit())
        && is_made_of(version, |byte| {
            byte.is_ascii_alphanumeric() || b".-+_".contains(&byte)
        })
}

fn is_a_package(package: &str) -> bool {
    let parts: Vec<&str> = match package.strip_prefix('@') {
        Some(scoped) => scoped.split('/').collect(),
        None => vec![package],
    };
    let expected = if package.starts_with('@') { 2 } else { 1 };
    parts.len() == expected
        && parts.iter().all(|part| {
            !part.starts_with(['.', '-'])
                && is_made_of(part, |byte| {
                    byte.is_ascii_lowercase() || byte.is_ascii_digit() || b"._-".contains(&byte)
                })
        })
}

fn is_made_of(text: &str, allowed: impl Fn(u8) -> bool) -> bool {
    !text.is_empty() && text.len() <= LONGEST_TEXT && text.bytes().all(allowed)
}

fn maker(author: &str) -> String {
    let name = author.split('<').next().unwrap_or(author);
    one_line(name)
}

fn one_line(text: &str) -> String {
    text.chars()
        .filter(|letter| !letter.is_control())
        .take(LONGEST_TEXT)
        .collect::<String>()
        .trim()
        .to_string()
}

#[cfg(test)]
pub mod tests {
    use std::path::Path;

    use serde_json::json;

    use super::*;

    pub const SHA256: &str = "b9bd8c8618e0d3d09786c541f80fca02b20e05e1b62b938f3d8d558f0ebbca4c";

    fn entry(id: &str, distribution: &Value) -> Value {
        json!({
            "id": id,
            "name": id.to_uppercase(),
            "version": "1.2.3",
            "authors": ["Acme <hello@example.com>"],
            "license": "MIT",
            "website": "https://example.com/acme",
            "distribution": distribution,
        })
    }

    fn binary(fields: &Value) -> Value {
        json!({"binary": {"darwin-aarch64": fields, "linux-x86_64": {"archive": "https://example.com/linux", "cmd": "./acme"}}})
    }

    fn agents(entries: &[Value]) -> Vec<ListedAgent> {
        parse(&json!({"version": "1.0.0", "agents": entries, "extensions": []}).to_string())
            .unwrap()
    }

    fn only(distribution: &Value) -> Option<ListedAgent> {
        agents(&[entry("acme", distribution)]).pop()
    }

    #[test]
    fn reads_a_program_with_a_checksum() {
        let fields = json!({"archive": "https://example.com/acme.tar.gz", "cmd": "./bin/acme", "sha256": SHA256, "args": ["acp"], "env": {"ACME_ACP": "on"}});
        let agent = only(&binary(&fields)).unwrap();
        assert_eq!(agent.shown_name, "ACME");
        assert_eq!(agent.maker.as_deref(), Some("Acme"));
        assert_eq!(agent.page.as_deref(), Some("https://example.com/acme"));
        let Get::Archive { download, run } = agent.get else {
            panic!("not an archive");
        };
        assert_eq!(download.program, Path::new("bin/acme"));
        assert_eq!(run.args, ["acp"]);
        assert_eq!(run.env["ACME_ACP"], "on");
    }

    #[test]
    fn reads_an_npm_package_and_its_exact_version() {
        let agent = only(&json!({"npx": {"package": "@acme/cli@1.2.3", "args": ["--acp"]}}));
        assert_eq!(
            agent.unwrap().get,
            Get::Npm {
                package: "@acme/cli".to_string(),
                version: "1.2.3".to_string(),
                run: RunWith {
                    args: vec!["--acp".to_string()],
                    env: BTreeMap::new(),
                },
            }
        );
    }

    #[test]
    fn says_why_tako_cant_install_one() {
        let why = |distribution: Value| match only(&distribution).unwrap().get {
            Get::Nothing { why } => why,
            other => panic!("tako can install {other:?}"),
        };
        let unchecked = json!({"archive": "https://example.com/acme.tar.gz", "cmd": "./acme"});
        assert_eq!(why(binary(&unchecked)), "No checksum: tako can't check it");
        assert_eq!(
            why(json!({"uvx": {"package": "acme==1.2.3"}})),
            "Needs Python: tako can't install it"
        );
        let linux = json!({"binary": {"linux-x86_64": {"archive": "https://example.com/a", "cmd": "./a", "sha256": SHA256}}});
        assert_eq!(why(linux), "Not for this Mac");
    }

    #[test]
    fn a_program_without_a_checksum_falls_back_to_npm() {
        let distribution = json!({
            "binary": {"darwin-aarch64": {"archive": "https://example.com/a", "cmd": "./a"}},
            "npx": {"package": "acme@1.2.3"},
        });
        assert!(matches!(only(&distribution).unwrap().get, Get::Npm { .. }));
    }

    #[test]
    fn leaves_out_an_agent_with_an_unsafe_value() {
        let program = |change: &dyn Fn(&mut Value)| {
            let mut fields =
                json!({"archive": "https://example.com/a", "cmd": "./a", "sha256": SHA256});
            change(&mut fields);
            only(&binary(&fields))
        };
        assert!(program(&|_| {}).is_some());
        assert!(program(&|fields| fields["archive"] = json!("http://example.com/a")).is_none());
        assert!(program(&|fields| fields["cmd"] = json!("../../bin/sh")).is_none());
        assert!(program(&|fields| fields["cmd"] = json!("/bin/sh")).is_none());
        assert!(program(&|fields| fields["sha256"] = json!("short")).is_none());
        assert!(program(&|fields| fields["env"] = json!({"DYLD_INSERT_LIBRARIES": "x"})).is_none());
        for package in [
            "acme@latest",
            "acme@^1.0.0",
            "../acme@1.0.0",
            "@a/b/c@1.0.0",
        ] {
            assert!(
                only(&json!({"npx": {"package": package}})).is_none(),
                "{package}"
            );
        }
        let fine = json!({"npx": {"package": "acme@1.2.3"}});
        assert!(agents(&[entry("../acme", &fine)]).is_empty());
    }

    #[test]
    fn one_entry_tako_cant_read_doesnt_hide_the_rest() {
        let fine = json!({"npx": {"package": "acme@1.2.3"}});
        let listed = agents(&[
            json!({"id": "odd"}),
            entry("zeta", &fine),
            entry("acme", &fine),
        ]);
        let names: Vec<_> = listed.iter().map(|agent| agent.name.as_str()).collect();
        assert_eq!(names, ["acme", "zeta"]);
    }

    #[test]
    fn only_a_higher_version_is_an_update() {
        let fine = json!({"npx": {"package": "acme@1.2.3"}});
        let installed = agents(&[entry("acme", &fine)]).remove(0);
        let with = |version: &str| ListedAgent {
            version: version.to_string(),
            ..installed.clone()
        };
        assert!(with("1.3.0").is_newer_than(&installed));
        assert!(!with("1.2.3").is_newer_than(&installed));
        assert!(!with("1.1.0").is_newer_than(&installed));
    }
}
