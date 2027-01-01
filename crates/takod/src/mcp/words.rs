use std::collections::BTreeSet;
use std::sync::Arc;

use tako_redact::redact;

use crate::daemon::Daemon;

pub(super) struct Words {
    pub(super) secrets: Arc<[String]>,
}

impl Words {
    pub(super) fn of(daemon: &Daemon) -> Words {
        Words {
            secrets: daemon.secret_values(),
        }
    }

    pub(super) fn one_line(
        &self,
        field: &str,
        text: &str,
        longest: usize,
    ) -> Result<String, String> {
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        if text.is_empty() {
            return Err(format!("{field} needs a text."));
        }
        if text.chars().count() > longest {
            return Err(format!("Keep {field} under {longest} characters."));
        }
        Ok(redact(&text, &self.secrets))
    }

    pub(super) fn code(&self, field: &str, text: &str, longest: usize) -> Result<String, String> {
        let text = text.trim_matches('\n').trim_end();
        if text.trim().is_empty() {
            return Err(format!("{field} needs a text."));
        }
        if text.lines().count() > longest {
            return Err(format!("Keep {field} under {longest} lines."));
        }
        Ok(redact(text, &self.secrets))
    }
}

pub(super) fn are_different(texts: &[String]) -> bool {
    let names: BTreeSet<String> = texts.iter().map(|text| text.to_lowercase()).collect();
    names.len() == texts.len()
}
