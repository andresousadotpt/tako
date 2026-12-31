use std::collections::BTreeMap;
use std::io;

use serde::Serialize;
use tako_protocol::learner::{Ability, Share, SkillDial};
use tako_protocol::storage::RepoId;
use tako_protocol::task::Confidence;

use super::events::Happened;
use super::level::Standing;
use super::tags::{self, Tagged};
use super::{Learner, locked, results};
use crate::trust::record::{create_folder, repo_folder};
use crate::{atomic, timestamp};

pub const AREAS_FILE: &str = "areas.json";

#[derive(Debug, Serialize)]
struct Areas<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    commit: Option<&'a str>,
    files: BTreeMap<&'a str, FileArea<'a>>,
}

#[derive(Debug, Default, Serialize)]
struct FileArea<'a> {
    #[serde(skip_serializing_if = "<[String]>::is_empty")]
    concepts: &'a [String],
    #[serde(flatten)]
    numbers: Option<Numbers>,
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
        let written =
            tags::read(&self.home, repo).and_then(|tagged| self.write_areas(repo, &tagged));
        if let Err(error) = written {
            tracing::warn!(%repo, %error, "can't write what you know in a repo");
        }
    }

    pub(super) fn write_areas(&self, repo: &RepoId, tagged: &Tagged) -> io::Result<()> {
        if self.knows_nothing_about(repo, tagged) {
            return Ok(());
        }
        let mut logs = self.logs();
        let log = logs.of_repo(repo);
        let mut files: BTreeMap<&str, FileArea> = BTreeMap::new();
        for file in log.files_in("") {
            files.entry(file).or_default().numbers = Some(Numbers::of(&log.of_file(file)));
        }
        for (file, concepts) in &tagged.files {
            files.entry(file).or_default().concepts = concepts;
        }
        let mut text = serde_json::to_string_pretty(&Areas {
            commit: tagged.commit.as_deref(),
            files,
        })?;
        text.push('\n');
        let path = repo_folder(&self.home, repo).join(AREAS_FILE);
        path.parent().map(create_folder).transpose()?;
        atomic::replace_file(&path, text.as_bytes())
    }

    pub(super) fn knows_nothing_about(&self, repo: &RepoId, tagged: &Tagged) -> bool {
        tagged.files.is_empty() && self.logs().of_repo(repo).is_empty()
    }
}
