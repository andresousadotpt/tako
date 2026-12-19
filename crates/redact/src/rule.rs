use std::ops::Range;
use std::sync::OnceLock;

use regex::bytes::{Captures, Regex};

use crate::allowlist::{Allowlist, Finding};
use crate::entropy;
use crate::pattern;
use crate::rule_file::RuleSpec;

pub struct Rule {
    pub id: String,
    pub pattern: String,
    pub keywords: Vec<String>,
    regex: OnceLock<Regex>,
    secret_group: usize,
    entropy: Option<f64>,
    allowlists: Vec<Allowlist>,
}

impl Rule {
    pub fn compile(spec: RuleSpec) -> Result<Option<Rule>, regex::Error> {
        let Some(pattern) = spec.regex.filter(|_| spec.path.is_none()) else {
            return Ok(None);
        };
        let allowlists = compile_allowlists(&spec.allowlists)?;
        Ok(Some(Rule {
            id: spec.id,
            pattern,
            keywords: spec.keywords,
            regex: OnceLock::new(),
            secret_group: spec.secret_group,
            entropy: spec.entropy,
            allowlists,
        }))
    }

    pub fn find(&self, text: &str, global_allowlists: &[Allowlist]) -> Vec<Range<usize>> {
        self.regex()
            .captures_iter(text.as_bytes())
            .filter_map(|captures| {
                let secret = self.secret_range(&captures);
                let finding = Finding {
                    secret: text.get(secret.clone())?,
                    whole_match: text.get(captures.get(0)?.range())?,
                    line: line_around(text, &secret),
                };
                self.is_secret(&finding, global_allowlists)
                    .then_some(secret)
            })
            .collect()
    }

    fn regex(&self) -> &Regex {
        self.regex.get_or_init(|| {
            pattern::regex(&self.pattern).unwrap_or_else(|error| {
                panic!("gitleaks rule {} doesn't compile: {error}", self.id)
            })
        })
    }

    fn secret_range(&self, captures: &Captures<'_>) -> Range<usize> {
        let whole_match = captures
            .get(0)
            .map(|found| found.range())
            .unwrap_or_default();
        if self.secret_group > 0 {
            return captures
                .get(self.secret_group)
                .map_or(whole_match, |found| found.range());
        }
        captures
            .iter()
            .skip(1)
            .flatten()
            .find(|group| !group.is_empty())
            .map_or(whole_match, |found| found.range())
    }

    fn is_secret(&self, finding: &Finding<'_>, global_allowlists: &[Allowlist]) -> bool {
        let entropy_is_high_enough = self
            .entropy
            .is_none_or(|threshold| entropy::shannon(finding.secret) > threshold);
        entropy_is_high_enough
            && !global_allowlists
                .iter()
                .chain(&self.allowlists)
                .any(|allowlist| allowlist.allows(finding))
    }
}

fn compile_allowlists(
    specs: &[crate::rule_file::AllowlistSpec],
) -> Result<Vec<Allowlist>, regex::Error> {
    let compiled: Result<Vec<Option<Allowlist>>, regex::Error> =
        specs.iter().map(Allowlist::compile).collect();
    Ok(compiled?.into_iter().flatten().collect())
}

fn line_around<'t>(text: &'t str, range: &Range<usize>) -> &'t str {
    let start = text[..range.start]
        .rfind('\n')
        .map_or(0, |newline| newline + 1);
    let end = text[range.end..]
        .find('\n')
        .map_or(text.len(), |newline| range.end + newline);
    &text[start..end]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_line_around_a_range() {
        let text = "one\ntwo three\nfour";
        assert_eq!(line_around(text, &(8..13)), "two three");
        assert_eq!(line_around(text, &(0..3)), "one");
    }
}
