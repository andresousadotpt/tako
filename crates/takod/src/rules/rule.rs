use std::fmt;

use globset::Glob;

use super::shell;

pub const ANY: &str = "*";
pub const SUBDOMAINS: &str = "*.";

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RuleType {
    Run,
    Edit,
    Read,
    Fetch,
    Mcp,
}

impl RuleType {
    pub const ALL: [RuleType; 5] = [
        RuleType::Run,
        RuleType::Edit,
        RuleType::Read,
        RuleType::Fetch,
        RuleType::Mcp,
    ];

    pub fn name(self) -> &'static str {
        match self {
            RuleType::Run => "run",
            RuleType::Edit => "edit",
            RuleType::Read => "read",
            RuleType::Fetch => "fetch",
            RuleType::Mcp => "mcp",
        }
    }

    fn named(name: &str) -> Option<RuleType> {
        RuleType::ALL.into_iter().find(|kind| kind.name() == name)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rule {
    pub body: String,
    pub pattern: Pattern,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pattern {
    Run(CommandPattern),
    Edit(String),
    Read(String),
    Fetch(HostPattern),
    Mcp(ToolPattern),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandPattern {
    pub words: Vec<String>,
    pub any_after: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostPattern {
    Exact(String),
    Subdomains(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolPattern {
    pub server: String,
    pub tool: Option<String>,
}

impl Rule {
    pub fn rule_type(&self) -> RuleType {
        match self.pattern {
            Pattern::Run(_) => RuleType::Run,
            Pattern::Edit(_) => RuleType::Edit,
            Pattern::Read(_) => RuleType::Read,
            Pattern::Fetch(_) => RuleType::Fetch,
            Pattern::Mcp(_) => RuleType::Mcp,
        }
    }
}

impl fmt::Display for Rule {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}({})", self.rule_type().name(), self.body)
    }
}

impl CommandPattern {
    pub fn matches(&self, command: &[String]) -> bool {
        let starts = command.len() >= self.words.len()
            && self
                .words
                .iter()
                .zip(command)
                .all(|(word, given)| word == given);
        starts && (self.any_after || command.len() == self.words.len())
    }

    pub fn appears_in(&self, words: &[String]) -> bool {
        !self.words.is_empty() && words.windows(self.words.len()).any(|run| run == self.words)
    }
}

impl HostPattern {
    pub fn matches(&self, host: &str) -> bool {
        match self {
            HostPattern::Exact(exact) => host == exact,
            HostPattern::Subdomains(domain) => host
                .strip_suffix(domain.as_str())
                .is_some_and(|start| start.len() > 1 && start.ends_with('.')),
        }
    }
}

impl ToolPattern {
    pub fn matches(&self, server: &str, tool: &str) -> bool {
        self.server == server && self.tool.as_deref().is_none_or(|own| own == tool)
    }
}

pub fn parse(text: &str) -> Result<Rule, String> {
    let (rule_type, body) = split_call(text.trim())?;
    let body = body.trim();
    if body.is_empty() {
        return Err(format!(
            "{}() needs something inside the brackets.",
            rule_type.name()
        ));
    }
    let pattern = match rule_type {
        RuleType::Run => Pattern::Run(command_pattern(body)?),
        RuleType::Edit => Pattern::Edit(path_pattern(body)?),
        RuleType::Read => Pattern::Read(path_pattern(body)?),
        RuleType::Fetch => Pattern::Fetch(host_pattern(body)?),
        RuleType::Mcp => Pattern::Mcp(tool_pattern(body)?),
    };
    Ok(Rule {
        body: body.to_string(),
        pattern,
    })
}

fn split_call(text: &str) -> Result<(RuleType, &str), String> {
    let shape = || format!("{text:?} isn't a rule. A rule looks like run(npm test *).");
    let (name, rest) = text.split_once('(').ok_or_else(shape)?;
    let body = rest.strip_suffix(')').ok_or_else(shape)?;
    let rule_type = RuleType::named(name.trim()).ok_or_else(|| {
        format!("{name:?} isn't a rule type. Use run, edit, read, fetch, or mcp.")
    })?;
    Ok((rule_type, body))
}

fn command_pattern(body: &str) -> Result<CommandPattern, String> {
    let mut words = shell::one_command(body)
        .ok_or_else(|| format!("run({body}) must hold one plain command, like npm test *."))?;
    let any_after = words.last().is_some_and(|word| word == ANY);
    if any_after {
        words.pop();
    }
    if words.is_empty() || words.iter().any(|word| word.contains('*')) {
        return Err("In run(), * can only be the last word, like npm test *.".to_string());
    }
    Ok(CommandPattern { words, any_after })
}

fn path_pattern(body: &str) -> Result<String, String> {
    Glob::new(body)
        .map(|_| body.to_string())
        .map_err(|error| format!("{body} isn't a path pattern: {error}."))
}

fn host_pattern(body: &str) -> Result<HostPattern, String> {
    let host = body.to_ascii_lowercase();
    let (pattern, name) = match host.strip_prefix(SUBDOMAINS) {
        Some(domain) => (HostPattern::Subdomains(domain.to_string()), domain),
        None => (HostPattern::Exact(host.clone()), host.as_str()),
    };
    let is_plain = !name.is_empty()
        && name
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || matches!(character, '.' | '-'));
    if is_plain {
        Ok(pattern)
    } else {
        Err(format!(
            "fetch() takes a host, like example.com or *.example.com, not {body:?}."
        ))
    }
}

fn tool_pattern(body: &str) -> Result<ToolPattern, String> {
    let shape = || format!("mcp() takes server/tool or server/*, not {body:?}.");
    let (server, tool) = body.split_once('/').ok_or_else(shape)?;
    let has_star = |name: &str| name.contains('*');
    if server.is_empty() || tool.is_empty() || has_star(server) || tool.contains('/') {
        return Err(shape());
    }
    let tool = match tool {
        ANY => None,
        named if has_star(named) => return Err(shape()),
        named => Some(named.to_string()),
    };
    Ok(ToolPattern {
        server: server.to_string(),
        tool,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(text: &str) -> Vec<String> {
        text.split_whitespace().map(str::to_string).collect()
    }

    fn command(text: &str) -> CommandPattern {
        match parse(text).unwrap().pattern {
            Pattern::Run(pattern) => pattern,
            other => panic!("expected a run rule, got {other:?}"),
        }
    }

    #[test]
    fn reads_every_rule_type() {
        let types: Vec<RuleType> = [
            "run(npm test *)",
            "edit(src/**)",
            "read(.env)",
            "fetch(*.example.com)",
            "mcp(linear/list_issues)",
        ]
        .iter()
        .map(|text| parse(text).unwrap().rule_type())
        .collect();
        assert_eq!(types, RuleType::ALL);
    }

    #[test]
    fn shows_a_rule_the_way_you_wrote_it() {
        assert_eq!(
            parse(" run( npm test * ) ").unwrap().to_string(),
            "run(npm test *)"
        );
    }

    #[test]
    fn a_last_star_matches_more_words_or_none() {
        let pattern = command("run(npm test *)");
        assert!(pattern.matches(&words("npm test")));
        assert!(pattern.matches(&words("npm test -- --watch=false")));
        assert!(!pattern.matches(&words("npm install")));
    }

    #[test]
    fn with_no_star_the_command_must_be_exact() {
        let pattern = command("run(cargo fmt)");
        assert!(pattern.matches(&words("cargo fmt")));
        assert!(!pattern.matches(&words("cargo fmt --all")));
    }

    #[test]
    fn a_star_anywhere_else_is_an_error() {
        for text in ["run(npm * test)", "run(ls *.rs)", "run(*)"] {
            assert!(parse(text).unwrap_err().contains("last word"), "{text}");
        }
    }

    #[test]
    fn hosts_match_exactly_or_by_subdomain() {
        let Pattern::Fetch(exact) = parse("fetch(Example.com)").unwrap().pattern else {
            panic!("expected fetch");
        };
        assert!(exact.matches("example.com"));
        assert!(!exact.matches("api.example.com"));
        let Pattern::Fetch(subdomains) = parse("fetch(*.example.com)").unwrap().pattern else {
            panic!("expected fetch");
        };
        assert!(subdomains.matches("api.example.com"));
        assert!(!subdomains.matches("example.com"));
        assert!(!subdomains.matches("badexample.com"));
    }

    #[test]
    fn mcp_matches_one_tool_or_every_tool() {
        let Pattern::Mcp(one) = parse("mcp(linear/list_issues)").unwrap().pattern else {
            panic!("expected mcp");
        };
        assert!(one.matches("linear", "list_issues"));
        assert!(!one.matches("linear", "create_issue"));
        let Pattern::Mcp(every) = parse("mcp(linear/*)").unwrap().pattern else {
            panic!("expected mcp");
        };
        assert!(every.matches("linear", "create_issue"));
        assert!(!every.matches("github", "create_issue"));
    }

    #[test]
    fn bad_rules_say_why() {
        let cases = [
            ("npm test", "isn't a rule"),
            ("exec(ls)", "isn't a rule type"),
            ("run()", "needs something"),
            ("run(a && b)", "one plain command"),
            ("edit(src/[a)", "isn't a path pattern"),
            ("fetch(https://example.com)", "takes a host"),
            ("fetch(a*.example.com)", "takes a host"),
            ("mcp(linear)", "server/tool"),
            ("mcp(linear/list_*)", "server/tool"),
        ];
        for (text, expected) in cases {
            let error = parse(text).unwrap_err();
            assert!(error.contains(expected), "{text}: {error}");
        }
    }
}
