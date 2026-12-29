use std::path::PathBuf;

use super::{Outside, PathRule, SandboxError, SandboxPolicy, checked_path};

const HEADER: [&str; 5] = [
    "(version 1)",
    "(allow default)",
    "(deny lsopen)",
    "(deny appleevent-send)",
    "(deny file-write*)",
];
const CLOSED: [&str; 5] = [
    "(deny mach-lookup)",
    "(allow mach-lookup
    (global-name \"com.apple.bsd.dirhelper\")
    (global-name \"com.apple.diagnosticd\")
    (global-name \"com.apple.logd\")
    (global-name \"com.apple.system.notification_center\")
    (global-name \"com.apple.system.opendirectoryd.libinfo\")
    (global-name \"com.apple.system.opendirectoryd.membership\"))",
    "(deny signal)",
    "(allow signal (target same-sandbox))",
    "(deny network*)",
];
const REGEX_SPECIAL: &str = "\\.^$|?*+()[]{}";
const INDENT: &str = "    ";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rendered {
    pub text: String,
    pub params: Vec<(String, String)>,
}

#[derive(Default)]
struct Builder {
    lines: Vec<String>,
    params: Vec<(String, String)>,
}

pub fn render(policy: &SandboxPolicy) -> Result<Rendered, SandboxError> {
    let mut builder = Builder::default();
    builder.lines.extend(HEADER.map(String::from));
    builder.block("allow file-write*", &policy.writes)?;
    builder.keep_links_out(&policy.never_links)?;
    builder.block("deny file-write*", &policy.protect)?;
    builder.block("allow file-write*", &policy.except)?;
    builder.block("deny file-read*", &policy.hidden)?;
    builder.hide_names(&policy.hidden_names);
    builder.block("allow file-read*", &folders(&policy.readable))?;
    builder.block("allow file-read-metadata", &files(&policy.folders))?;
    builder.block("deny network-outbound", &files(&policy.blocked_sockets))?;
    if policy.outside == Outside::Closed {
        builder.lines.extend(CLOSED.map(String::from));
    }
    Ok(Rendered {
        text: builder.lines.join("\n") + "\n",
        params: builder.params,
    })
}

pub fn escape_regex(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        if REGEX_SPECIAL.contains(character) {
            escaped.push('\\');
        }
        escaped.push(character);
    }
    escaped
}

impl Builder {
    fn keep_links_out(&mut self, paths: &[PathBuf]) -> Result<(), SandboxError> {
        for rule in files(paths) {
            let filter = self.filter(&rule)?;
            self.lines.push(format!(
                "(deny file-write-create\n{INDENT}(require-all {filter} (vnode-type SYMLINK)))"
            ));
        }
        Ok(())
    }

    fn hide_names(&mut self, names: &[String]) {
        for name in names {
            let param = self.param(format!("/{}$", escape_regex(name)));
            self.lines
                .push(format!("(deny file-read*\n{INDENT}(regex {param}))"));
        }
    }

    fn param(&mut self, value: String) -> String {
        let name = format!("P{}", self.params.len());
        let param = format!("(param \"{name}\")");
        self.params.push((name, value));
        param
    }

    fn block(&mut self, operation: &str, rules: &[PathRule]) -> Result<(), SandboxError> {
        if rules.is_empty() {
            return Ok(());
        }
        let filters = rules
            .iter()
            .map(|rule| self.filter(rule))
            .collect::<Result<Vec<_>, _>>()?;
        let body = filters
            .iter()
            .map(|filter| format!("{INDENT}{filter}"))
            .collect::<Vec<_>>()
            .join("\n");
        self.lines.push(format!("({operation}\n{body})"));
        Ok(())
    }

    fn filter(&mut self, rule: &PathRule) -> Result<String, SandboxError> {
        let path = checked_path(rule.path())?;
        let (value, filter) = match rule {
            PathRule::Folder(_) => (path.to_string(), "(subpath {param})"),
            PathRule::File(_) => (path.to_string(), "(literal {param})"),
            PathRule::Prefix(_) => (escape_regex(path), "(regex (string-append \"^\" {param}))"),
        };
        let param = self.param(value);
        Ok(filter.replace("{param}", &param))
    }
}

fn folders(paths: &[PathBuf]) -> Vec<PathRule> {
    paths.iter().cloned().map(PathRule::Folder).collect()
}

fn files(paths: &[PathBuf]) -> Vec<PathRule> {
    paths.iter().cloned().map(PathRule::File).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(path: &str) -> PathRule {
        PathRule::Folder(PathBuf::from(path))
    }

    fn policy() -> SandboxPolicy {
        SandboxPolicy {
            profile_file: PathBuf::from("/private/var/t/sandbox.sb"),
            writes: vec![
                folder("/private/var/t/worktree"),
                PathRule::Prefix(PathBuf::from("/Users/example/.claude.json")),
                PathRule::File(PathBuf::from("/dev/null")),
            ],
            never_links: Vec::new(),
            protect: vec![folder("/Users/example/.claude/hooks")],
            except: vec![folder("/Users/example/.claude/projects/-a")],
            hidden: vec![folder("/Users/example/.ssh")],
            hidden_names: vec!["tsconfig.json".to_string()],
            readable: vec![PathBuf::from("/Users/example/.tako/adapters/x")],
            folders: vec![PathBuf::from("/Users/example/.tako")],
            blocked_sockets: vec![PathBuf::from("/Users/example/.tako/takod.sock")],
            outside: Outside::Open,
            env: Vec::new(),
        }
    }

    const EXPECTED: &str = r#"(version 1)
(allow default)
(deny lsopen)
(deny appleevent-send)
(deny file-write*)
(allow file-write*
    (subpath (param "P0"))
    (regex (string-append "^" (param "P1")))
    (literal (param "P2")))
(deny file-write*
    (subpath (param "P3")))
(allow file-write*
    (subpath (param "P4")))
(deny file-read*
    (subpath (param "P5")))
(deny file-read*
    (regex (param "P6")))
(allow file-read*
    (subpath (param "P7")))
(allow file-read-metadata
    (literal (param "P8")))
(deny network-outbound
    (literal (param "P9")))
"#;

    #[test]
    fn a_path_that_is_never_a_link_gets_its_own_rule_after_the_writes() {
        let lock = PathBuf::from("/repos/api/Cargo.lock");
        let policy = SandboxPolicy {
            writes: vec![PathRule::File(lock.clone())],
            never_links: vec![lock],
            ..SandboxPolicy::default()
        };
        let expected = r#"(version 1)
(allow default)
(deny lsopen)
(deny appleevent-send)
(deny file-write*)
(allow file-write*
    (literal (param "P0")))
(deny file-write-create
    (require-all (literal (param "P1")) (vnode-type SYMLINK)))
"#;
        assert_eq!(render(&policy).unwrap().text, expected);
    }

    #[test]
    fn renders_the_blocks_in_order() {
        assert_eq!(render(&policy()).unwrap().text, EXPECTED);
    }

    #[test]
    fn a_closed_outside_ends_with_no_network_and_nothing_opens_it_again() {
        let closed = SandboxPolicy {
            outside: Outside::Closed,
            ..policy()
        };
        let text = render(&closed).unwrap().text;
        let added = text.strip_prefix(EXPECTED).unwrap();
        assert!(added.starts_with("(deny mach-lookup)\n(allow mach-lookup\n"));
        let end = "(deny signal)\n(allow signal (target same-sandbox))\n(deny network*)\n";
        assert!(added.ends_with(end), "{added}");
        assert!(!text.contains("allow network"));
    }

    #[test]
    fn a_closed_outside_reaches_no_service_that_keeps_secrets_or_uses_the_network() {
        let allowed = CLOSED[1];
        for service in [
            "nsurlsessiond",
            "dnssd",
            "SecurityServer",
            "securityd",
            "pasteboard",
            "launchservicesd",
        ] {
            assert!(!allowed.contains(service), "{service}");
        }
    }

    #[test]
    fn passes_each_path_as_a_param() {
        let params = render(&policy()).unwrap().params;
        assert_eq!(
            params,
            [
                ("P0", "/private/var/t/worktree"),
                ("P1", "/Users/example/\\.claude\\.json"),
                ("P2", "/dev/null"),
                ("P3", "/Users/example/.claude/hooks"),
                ("P4", "/Users/example/.claude/projects/-a"),
                ("P5", "/Users/example/.ssh"),
                ("P6", "/tsconfig\\.json$"),
                ("P7", "/Users/example/.tako/adapters/x"),
                ("P8", "/Users/example/.tako"),
                ("P9", "/Users/example/.tako/takod.sock"),
            ]
            .map(|(name, value)| (name.to_string(), value.to_string()))
        );
    }

    #[test]
    fn a_path_that_could_break_the_profile_stays_a_param() {
        let hostile = "/Users/example/x\")(allow file-write* (subpath \"/\"))\n.";
        let mut policy = policy();
        policy.writes = vec![folder(hostile)];
        policy.protect = vec![PathRule::Prefix(PathBuf::from(hostile))];
        let rendered = render(&policy).unwrap();
        assert!(!rendered.text.contains('/'));
        assert!(!rendered.text.contains("x\""));
        assert_eq!(rendered.params[0].1, hostile);
    }

    #[test]
    fn no_path_ever_reaches_the_text() {
        assert!(!render(&policy()).unwrap().text.contains('/'));
    }

    #[test]
    fn an_empty_list_leaves_out_its_block() {
        let rendered = render(&SandboxPolicy::default()).unwrap();
        assert_eq!(rendered.text, HEADER.join("\n") + "\n");
        assert!(rendered.params.is_empty());
    }

    #[test]
    fn escapes_every_regex_character() {
        assert_eq!(
            escape_regex("/a.b+c(d)[e]{f}^$|?*\\"),
            "/a\\.b\\+c\\(d\\)\\[e\\]\\{f\\}\\^\\$\\|\\?\\*\\\\"
        );
    }

    #[test]
    fn a_relative_path_is_refused() {
        let mut policy = policy();
        policy.hidden = vec![folder(".ssh")];
        assert!(matches!(render(&policy), Err(SandboxError::BadPath(_))));
    }
}
