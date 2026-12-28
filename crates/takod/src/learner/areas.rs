use std::collections::BTreeMap;
use std::io;

use serde::Serialize;
use tako_protocol::learner::{Ability, Share, SkillDial};
use tako_protocol::storage::RepoId;
use tako_protocol::task::Confidence;

use super::events::Happened;
use super::level::Standing;
use super::results;
use super::{Learner, locked};
use crate::trust::record::repo_folder;
use crate::{atomic, timestamp};

pub const AREAS_FILE: &str = "areas.json";

#[derive(Debug, Serialize)]
struct Areas<'a> {
    files: BTreeMap<&'a str, Numbers>,
}

#[derive(Debug, Serialize)]
struct Numbers {
    level: u8,
    #[serde(skip_serializing_if = "Option::is_none")]
    last_proven: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    next_check: Option<String>,
    skill_dial: SkillDial,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    right: BTreeMap<Ability, Share>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    right_when: BTreeMap<Confidence, Share>,
}

impl Numbers {
    fn of(events: &[&Happened]) -> Numbers {
        let standing = Standing::of(events);
        let abilities = results::abilities(events).into_iter();
        let confidences = results::calibration(events).into_iter();
        Numbers {
            level: standing.level,
            last_proven: standing.last_proven.map(timestamp::of),
            next_check: standing.next_check.map(timestamp::of),
            skill_dial: results::skill_dial(standing.level, events),
            right: abilities
                .filter(|own| own.right.answers > 0)
                .map(|own| (own.ability, own.right))
                .collect(),
            right_when: confidences
                .filter(|own| own.right.answers > 0)
                .map(|own| (own.confidence, own.right))
                .collect(),
        }
    }
}

impl Learner {
    pub fn write_numbers(&self, repo: &RepoId) {
        let _one_at_a_time = locked(&self.writing);
        if self.logs().of_repo(repo).is_empty() {
            return;
        }
        let written = self.numbers_of(repo).and_then(|text| {
            let path = repo_folder(&self.home, repo).join(AREAS_FILE);
            atomic::replace_file(&path, text.as_bytes())
        });
        if let Err(error) = written {
            tracing::warn!(%repo, %error, "can't write what you know in a repo");
        }
    }

    fn numbers_of(&self, repo: &RepoId) -> io::Result<String> {
        let mut logs = self.logs();
        let log = logs.of_repo(repo);
        let numbers = |file| (file, Numbers::of(&log.of_file(file)));
        let files = log.files_in("").into_iter().map(numbers).collect();
        let mut text = serde_json::to_string_pretty(&Areas { files })?;
        text.push('\n');
        Ok(text)
    }
}
