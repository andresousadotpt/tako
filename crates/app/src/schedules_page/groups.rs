use tako_protocol::schedule::{Schedule, ScheduleList};
use tako_protocol::storage::RepoId;

pub struct Group<'a> {
    pub repo: Option<&'a RepoId>,
    pub schedules: Vec<&'a Schedule>,
}

pub fn groups(list: &ScheduleList) -> Vec<Group<'_>> {
    let mut groups: Vec<Group> = Vec::new();
    for schedule in &list.schedules {
        let repo = schedule.id.repo.as_ref();
        match groups.iter_mut().find(|group| group.repo == repo) {
            Some(group) => group.schedules.push(schedule),
            None => groups.push(Group {
                repo,
                schedules: vec![schedule],
            }),
        }
    }
    groups.sort_by_key(|group| group.repo.is_some());
    groups
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use tako_protocol::schedule::{ScheduleContent, ScheduleFields, ScheduleId};

    use super::*;

    fn schedule(repo: Option<&str>, name: &str) -> Schedule {
        Schedule {
            id: ScheduleId {
                repo: repo.map(|repo| RepoId(repo.to_string())),
                name: name.to_string(),
            },
            path: PathBuf::new(),
            content: ScheduleContent::Fields(ScheduleFields {
                run: "ls".to_string(),
                cron: "0 3 * * *".to_string(),
                when: "every day at 03:00".to_string(),
            }),
            folder: PathBuf::new(),
            on: true,
            next: None,
            last_runs: Vec::new(),
        }
    }

    #[test]
    fn yours_come_first_then_one_group_per_repo() {
        let list = ScheduleList {
            schedules: vec![
                schedule(Some("web"), "tests"),
                schedule(None, "backup"),
                schedule(Some("api"), "tests"),
                schedule(Some("web"), "stale"),
            ],
            not_trusted: Vec::new(),
        };
        let shown: Vec<(Option<&str>, usize)> = groups(&list)
            .iter()
            .map(|group| {
                let repo = group.repo.map(|repo| repo.0.as_str());
                (repo, group.schedules.len())
            })
            .collect();
        assert_eq!(shown, [(None, 1), (Some("web"), 2), (Some("api"), 1)]);
    }
}
