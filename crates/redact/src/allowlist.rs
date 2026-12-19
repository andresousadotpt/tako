use aho_corasick::AhoCorasick;
use regex::bytes::RegexSet;

use crate::pattern;
use crate::rule_file::AllowlistSpec;

pub struct Finding<'t> {
    pub secret: &'t str,
    pub whole_match: &'t str,
    pub line: &'t str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Target {
    Secret,
    WholeMatch,
    Line,
}

impl Target {
    fn from_spec(name: Option<&str>) -> Target {
        match name {
            Some("match") => Target::WholeMatch,
            Some("line") => Target::Line,
            _ => Target::Secret,
        }
    }

    fn pick<'t>(self, finding: &Finding<'t>) -> &'t str {
        match self {
            Target::Secret => finding.secret,
            Target::WholeMatch => finding.whole_match,
            Target::Line => finding.line,
        }
    }
}

pub struct Allowlist {
    target: Target,
    regexes: Option<RegexSet>,
    stopwords: Option<AhoCorasick>,
    needs_every_check: bool,
}

impl Allowlist {
    pub fn compile(spec: &AllowlistSpec) -> Result<Option<Allowlist>, regex::Error> {
        let needs_every_check = spec.condition.as_deref() == Some("AND");
        let needs_a_file_or_commit = !spec.paths.is_empty() || !spec.commits.is_empty();
        if needs_every_check && needs_a_file_or_commit {
            return Ok(None);
        }
        let regexes = compile_regexes(&spec.regexes)?;
        let stopwords = compile_stopwords(&spec.stopwords);
        if regexes.is_none() && stopwords.is_none() {
            return Ok(None);
        }
        Ok(Some(Allowlist {
            target: Target::from_spec(spec.regex_target.as_deref()),
            regexes,
            stopwords,
            needs_every_check,
        }))
    }

    pub fn allows(&self, finding: &Finding<'_>) -> bool {
        let target = self.target.pick(finding).as_bytes();
        let regex_allows = self.regexes.as_ref().map(|set| set.is_match(target));
        let stopword_allows = self
            .stopwords
            .as_ref()
            .map(|words| words.is_match(finding.secret));
        let checks = [regex_allows, stopword_allows].into_iter().flatten();
        if self.needs_every_check {
            checks.into_iter().all(|allowed| allowed)
        } else {
            checks.into_iter().any(|allowed| allowed)
        }
    }
}

fn compile_regexes(regexes: &[String]) -> Result<Option<RegexSet>, regex::Error> {
    if regexes.is_empty() {
        return Ok(None);
    }
    pattern::set(regexes.iter().map(String::as_str)).map(Some)
}

fn compile_stopwords(stopwords: &[String]) -> Option<AhoCorasick> {
    if stopwords.is_empty() {
        return None;
    }
    AhoCorasick::builder()
        .ascii_case_insensitive(true)
        .build(stopwords)
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(regexes: &[&str], stopwords: &[&str]) -> AllowlistSpec {
        AllowlistSpec {
            regexes: regexes.iter().map(ToString::to_string).collect(),
            stopwords: stopwords.iter().map(ToString::to_string).collect(),
            ..AllowlistSpec::default()
        }
    }

    fn finding(secret: &str) -> Finding<'_> {
        Finding {
            secret,
            whole_match: secret,
            line: secret,
        }
    }

    #[test]
    fn a_regex_allows_a_secret() {
        let allowlist = Allowlist::compile(&spec(&[".+EXAMPLE$"], &[]))
            .unwrap()
            .unwrap();
        assert!(allowlist.allows(&finding("KEYEXAMPLE")));
        assert!(!allowlist.allows(&finding("KEYREAL")));
    }

    #[test]
    fn a_stopword_allows_a_secret_in_any_case() {
        let allowlist = Allowlist::compile(&spec(&[], &["sample"]))
            .unwrap()
            .unwrap();
        assert!(allowlist.allows(&finding("mySAMPLEvalue")));
    }

    #[test]
    fn and_with_a_path_never_applies() {
        let mut and_spec = spec(&["x"], &[]);
        and_spec.condition = Some("AND".to_string());
        and_spec.paths = vec!["README".to_string()];
        assert!(Allowlist::compile(&and_spec).unwrap().is_none());
    }

    #[test]
    fn and_needs_every_check() {
        let mut and_spec = spec(&["^abc"], &["zzz"]);
        and_spec.condition = Some("AND".to_string());
        let allowlist = Allowlist::compile(&and_spec).unwrap().unwrap();
        assert!(!allowlist.allows(&finding("abc123")));
        assert!(allowlist.allows(&finding("abczzz")));
    }
}
