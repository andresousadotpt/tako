use std::cmp::Reverse;
use std::path::PathBuf;

use tako_protocol::repo_settings::LearningDial;
use tako_protocol::storage::RepoId;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sort {
    Recent,
    Name,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoRow {
    pub repo: RepoId,
    pub name: String,
    pub folders: Vec<PathBuf>,
    pub last_used: Option<u64>,
    pub dial: Option<LearningDial>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wanted {
    pub query: String,
    pub dial: Option<LearningDial>,
    pub sort: Sort,
}

impl Sort {
    pub const ALL: [Sort; 2] = [Sort::Recent, Sort::Name];

    pub fn label(self) -> &'static str {
        match self {
            Sort::Recent => "Recent",
            Sort::Name => "Name",
        }
    }
}

impl RepoRow {
    fn has(&self, words: &str) -> bool {
        let folders = self.folders.iter().map(|folder| folder.display());
        let folders: String = folders.map(|folder| format!("{folder}\n")).collect();
        let text = format!("{}\n{}\n{folders}", self.name, self.repo).to_lowercase();
        words
            .to_lowercase()
            .split_whitespace()
            .all(|word| text.contains(word))
    }
}

impl Wanted {
    pub fn rows(&self, mut rows: Vec<RepoRow>) -> Vec<RepoRow> {
        rows.retain(|row| row.has(&self.query) && (self.dial.is_none() || row.dial == self.dial));
        match self.sort {
            Sort::Recent => rows.sort_by_key(|row| Reverse(row.last_used)),
            Sort::Name => {
                rows.sort_by_cached_key(|row| (row.name.to_lowercase(), row.repo.clone()))
            }
        }
        rows
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(name: &str, last_used: u64, dial: LearningDial) -> RepoRow {
        RepoRow {
            repo: RepoId(format!("github.com/acme/{name}")),
            name: name.to_string(),
            folders: vec![PathBuf::from("/Users/example/repos").join(name)],
            last_used: Some(last_used),
            dial: Some(dial),
        }
    }

    fn rows() -> Vec<RepoRow> {
        vec![
            row("web", 3, LearningDial::Learn),
            row("api", 1, LearningDial::Ship),
            row("Infra", 2, LearningDial::Ship),
        ]
    }

    fn names(query: &str, dial: Option<LearningDial>, sort: Sort) -> Vec<String> {
        let wanted = Wanted {
            query: query.to_string(),
            dial,
            sort,
        };
        let rows = wanted.rows(rows()).into_iter();
        rows.map(|row| row.name).collect()
    }

    #[test]
    fn the_repo_you_used_last_comes_first_or_the_first_letter() {
        assert_eq!(names("", None, Sort::Recent), ["web", "Infra", "api"]);
        assert_eq!(names("", None, Sort::Name), ["api", "Infra", "web"]);
        let mut older = rows();
        older[0].last_used = None;
        let wanted = Wanted {
            query: String::new(),
            dial: None,
            sort: Sort::Recent,
        };
        assert_eq!(wanted.rows(older)[2].name, "web");
    }

    #[test]
    fn a_search_needs_every_word_in_the_name_the_id_or_a_folder() {
        assert_eq!(names("ACME we", None, Sort::Recent), ["web"]);
        assert_eq!(names("repos/infra", None, Sort::Recent), ["Infra"]);
        assert!(names("web gitlab", None, Sort::Recent).is_empty());
    }

    #[test]
    fn the_filter_keeps_the_repos_with_that_dial() {
        let ship = Some(LearningDial::Ship);
        assert_eq!(names("", ship, Sort::Recent), ["Infra", "api"]);
        assert_eq!(names("inf", ship, Sort::Recent), ["Infra"]);
        assert!(names("", Some(LearningDial::Balanced), Sort::Recent).is_empty());
    }
}
