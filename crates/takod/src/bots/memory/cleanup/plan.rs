use std::collections::HashSet;

use serde::Deserialize;

use super::super::Fact;
use super::super::store::Named;
use crate::bots::memory::limits;
use crate::mcp::bot_tools::fits;

const MOST_TRIES: usize = 20;
const LONGEST_WHY: usize = 200;

#[derive(Debug, Default, PartialEq, Eq, Deserialize)]
pub struct Plan {
    #[serde(rename = "merge")]
    pub merges: Vec<Merge>,
    pub stale: Vec<Stale>,
}

#[derive(Debug, PartialEq, Eq, Deserialize)]
pub struct Merge {
    pub names: Vec<String>,
    pub description: String,
    pub text: String,
}

#[derive(Debug, PartialEq, Eq, Deserialize)]
pub struct Stale {
    pub name: String,
    pub why: String,
}

impl Plan {
    pub fn read(answer: &str, sent: &[Named<Fact>], known_values: &[String]) -> Option<Plan> {
        let starts = answer.match_indices('{').map(|(start, _)| start);
        let plan = starts.take(MOST_TRIES).find_map(|start| {
            let answer = &answer[start..];
            let mut values = serde_json::Deserializer::from_str(answer).into_iter::<Plan>();
            values.next()?.ok()
        })?;
        Some(plan.only_what_is_allowed(sent, known_values))
    }

    fn only_what_is_allowed(self, sent: &[Named<Fact>], known_values: &[String]) -> Plan {
        let mut free: HashSet<&str> = sent.iter().map(|fact| fact.name.as_str()).collect();
        let mut plan = Plan::default();
        for merge in self.merges {
            let names: HashSet<&str> = merge.names.iter().map(String::as_str).collect();
            let has_each_once = names.len() == merge.names.len() && names.len() > 1;
            let description = limits::description(&on_one_line(&merge.description), known_values);
            let text = limits::text(&merge.text, known_values);
            let (Ok(description), Ok(text)) = (description, text) else {
                continue;
            };
            if has_each_once && names.is_subset(&free) {
                free.retain(|name| !names.contains(name));
                plan.merges.push(Merge {
                    names: merge.names.clone(),
                    description,
                    text,
                });
            }
        }
        for stale in self.stale {
            let why = on_one_line(&stale.why);
            let fits = fits("reason", &why, LONGEST_WHY).is_ok();
            if fits && free.remove(stale.name.as_str()) {
                let why = tako_redact::redact(&why, known_values);
                plan.stale.push(Stale { why, ..stale });
            }
        }
        plan
    }
}

fn on_one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::super::super::fact::tests::fact;
    use super::*;

    fn sent() -> Vec<Named<Fact>> {
        let named = |name: &str| Named {
            name: name.to_string(),
            what: fact(name, "2026-12-20"),
        };
        vec![named("one"), named("two"), named("three")]
    }

    fn read(answer: &str) -> Option<Plan> {
        Plan::read(answer, &sent(), &[])
    }

    fn merge(names: &str) -> String {
        format!(r#"{{"names": [{names}], "description": "Both\nof them", "text": "All."}}"#)
    }

    #[test]
    fn reads_the_plan_also_with_words_around_it() {
        let both = merge(r#""one", "two""#);
        let answer = format!(
            "Here {{it}} is:\n```json\n{{\"merge\": [{both}], \"stale\": [{{\"name\": \"three\", \"why\": \"It moved.\"}}]}}\n```"
        );
        let plan = read(&answer).unwrap();
        assert_eq!(plan.merges[0].names, ["one", "two"]);
        assert_eq!(plan.merges[0].description, "Both of them");
        assert_eq!(plan.stale[0].name, "three");
        assert_eq!(read("I have no plan."), None);
        assert_eq!(read(r#"{"merge": [], "stale": []}"#), Some(Plan::default()));
    }

    #[test]
    fn leaves_out_what_makes_no_sense() {
        let merges = [
            merge(r#""one""#),
            merge(r#""one", "one""#),
            merge(r#""one", "four""#),
            merge(r#""one", "two""#),
            merge(r#""two", "three""#),
        ];
        let answer = format!(
            r#"{{"merge": [{}], "stale": [{{"name": "one", "why": "Gone."}}, {{"name": "three", "why": ""}}, {{"name": "../x", "why": "Gone."}}]}}"#,
            merges.join(", ")
        );
        let plan = read(&answer).unwrap();
        assert_eq!(plan.merges.len(), 1);
        assert_eq!(plan.merges[0].names, ["one", "two"]);
        assert!(plan.stale.is_empty());
    }
}
