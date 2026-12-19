use serde::Deserialize;

const GITLEAKS_RULES: &str = include_str!("../rules/gitleaks.toml");

#[derive(Debug, Deserialize)]
pub struct RuleFile {
    #[serde(default)]
    pub allowlist: AllowlistSpec,
    pub rules: Vec<RuleSpec>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuleSpec {
    pub id: String,
    pub regex: Option<String>,
    pub path: Option<String>,
    #[serde(default)]
    pub secret_group: usize,
    pub entropy: Option<f64>,
    #[serde(default)]
    pub keywords: Vec<String>,
    #[serde(default)]
    pub allowlists: Vec<AllowlistSpec>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AllowlistSpec {
    pub condition: Option<String>,
    pub regex_target: Option<String>,
    #[serde(default)]
    pub regexes: Vec<String>,
    #[serde(default)]
    pub stopwords: Vec<String>,
    #[serde(default)]
    pub paths: Vec<String>,
    #[serde(default)]
    pub commits: Vec<String>,
}

pub fn gitleaks() -> RuleFile {
    toml::from_str(GITLEAKS_RULES).expect("the vendored gitleaks rules must parse")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_vendored_rules_parse() {
        let file = gitleaks();
        assert!(file.rules.len() > 200);
        assert!(!file.allowlist.regexes.is_empty());
    }
}
