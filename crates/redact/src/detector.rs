use std::ops::Range;

use aho_corasick::AhoCorasick;
use regex::bytes::RegexSet;

use crate::allowlist::Allowlist;
use crate::pattern;
use crate::rule::Rule;
use crate::rule_file::{self, RuleFile};

pub struct Detector {
    keywords: AhoCorasick,
    rules_by_keyword: Vec<usize>,
    rules_without_keywords: Vec<usize>,
    patterns: RegexSet,
    rules: Vec<Rule>,
    global_allowlists: Vec<Allowlist>,
}

impl Detector {
    pub fn from_gitleaks_rules() -> Detector {
        Detector::compile(rule_file::gitleaks()).expect("the vendored gitleaks rules must compile")
    }

    pub fn compile(file: RuleFile) -> Result<Detector, regex::Error> {
        let rules = compile_rules(file.rules)?;
        let (keywords, rules_by_keyword) = keyword_index(&rules);
        let rules_without_keywords = rules
            .iter()
            .enumerate()
            .filter(|(_, rule)| rule.keywords.is_empty())
            .map(|(index, _)| index)
            .collect();
        let patterns = pattern::set(rules.iter().map(|rule| rule.pattern.as_str()))?;
        let global_allowlists = Allowlist::compile(&file.allowlist)?.into_iter().collect();
        Ok(Detector {
            keywords: AhoCorasick::builder()
                .ascii_case_insensitive(true)
                .build(keywords)
                .expect("gitleaks keywords must build"),
            rules_by_keyword,
            rules_without_keywords,
            patterns,
            rules,
            global_allowlists,
        })
    }

    pub fn find(&self, text: &str) -> Vec<Range<usize>> {
        let candidates = self.candidate_rules(text);
        if !candidates.contains(&true) {
            return Vec::new();
        }
        self.patterns
            .matches(text.as_bytes())
            .into_iter()
            .filter(|index| candidates[*index])
            .flat_map(|index| self.rules[index].find(text, &self.global_allowlists))
            .collect()
    }

    fn candidate_rules(&self, text: &str) -> Vec<bool> {
        let mut candidates = vec![false; self.rules.len()];
        for index in &self.rules_without_keywords {
            candidates[*index] = true;
        }
        for found in self.keywords.find_overlapping_iter(text) {
            candidates[self.rules_by_keyword[found.pattern().as_usize()]] = true;
        }
        candidates
    }
}

fn compile_rules(specs: Vec<rule_file::RuleSpec>) -> Result<Vec<Rule>, regex::Error> {
    let compiled: Result<Vec<Option<Rule>>, regex::Error> =
        specs.into_iter().map(Rule::compile).collect();
    Ok(compiled?.into_iter().flatten().collect())
}

fn keyword_index(rules: &[Rule]) -> (Vec<&str>, Vec<usize>) {
    rules
        .iter()
        .enumerate()
        .flat_map(|(index, rule)| rule.keywords.iter().map(move |word| (word.as_str(), index)))
        .unzip()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_gitleaks_rule_compiles() {
        let detector = Detector::from_gitleaks_rules();
        assert!(detector.rules.len() > 200);
        for rule in &detector.rules {
            assert!(
                pattern::regex(&rule.pattern).is_ok(),
                "rule {} doesn't compile",
                rule.id
            );
        }
    }

    #[test]
    fn text_with_no_keyword_skips_the_regexes() {
        let detector = Detector::from_gitleaks_rules();
        assert!(!detector.candidate_rules("1 + 1 = 2").contains(&true));
    }
}
