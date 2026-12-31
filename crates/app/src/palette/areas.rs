use tako_protocol::CallError;
use tako_protocol::learner::{GraphNode, LearnerGraphParams, LearnerGraphResult, WorkedOn};
use tako_protocol::storage::{ListedRepo, RepoId};
use tako_terminal::visible;

use crate::labels::brain_map as labels;
use crate::palette::newest::NewestText;
use crate::palette::rows::{Group, Mark, Pick, ROWS_PER_GROUP, Row, has_every_word};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PickedArea {
    pub repo: RepoId,
    pub path: String,
}

#[derive(Default)]
pub struct AreaSearch {
    text: NewestText,
    found: Vec<PickedArea>,
}

impl AreaSearch {
    pub fn found(&self) -> &[PickedArea] {
        &self.found
    }

    pub fn clear(&mut self) {
        self.text.clear();
        self.found.clear();
    }

    pub fn want(&mut self, text: String) {
        self.text.want(text);
    }

    pub fn next_call(&mut self) -> Option<LearnerGraphParams> {
        self.text.next_to_ask().map(|search| LearnerGraphParams {
            worked_on: WorkedOn::AnyTime,
            search,
            ..LearnerGraphParams::default()
        })
    }

    pub fn answer(&mut self, answer: Result<LearnerGraphResult, CallError>) {
        let Some(asked) = self.text.take_asked() else {
            return;
        };
        self.found = match answer {
            Ok(graph) => graph.nodes.into_iter().filter_map(area).collect(),
            Err(CallError::Closed) => return,
            Err(_) => Vec::new(),
        };
        self.text.is_answered(asked);
    }
}

fn area(node: GraphNode) -> Option<PickedArea> {
    match node {
        GraphNode::Code { repo, path, .. } => Some(PickedArea { repo, path }),
        GraphNode::Concept { .. } | GraphNode::ClosedRepo { .. } => None,
    }
}

pub fn group(query: &str, areas: &[PickedArea], repos: &[ListedRepo]) -> Option<Group> {
    let has_a_folder = |area: &&PickedArea| {
        let mut listed = repos.iter().filter(|listed| listed.repo == area.repo);
        listed.any(|listed| !listed.folders.is_empty())
    };
    let rows: Vec<Row> = areas
        .iter()
        .filter(has_a_folder)
        .filter(|area| has_every_word(&place(area), query))
        .take(ROWS_PER_GROUP)
        .map(row)
        .collect();
    (!rows.is_empty()).then_some(Group {
        rows,
        ..Group::with_heading(labels::CODE_AREAS)
    })
}

fn place(area: &PickedArea) -> String {
    let repo = area.repo.0.rsplit('/').next().unwrap_or_default();
    visible(&format!("{repo}/{}", area.path.trim_end_matches('/')))
}

fn row(area: &PickedArea) -> Row {
    Row {
        mark: Mark::Repo(area.repo.0.clone()),
        title: labels::take_a_tour_of(&place(area)),
        detail: None,
        badges: Vec::new(),
        waits: false,
        card: false,
        pick: Pick::Area(area.clone()),
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    const API: &str = "github.com/acme/api";

    fn found(paths: &[&str]) -> LearnerGraphResult {
        let nodes = paths.iter().map(|path| GraphNode::Code {
            repo: RepoId(API.to_string()),
            path: path.to_string(),
            level: 0,
        });
        LearnerGraphResult {
            nodes: nodes.collect(),
            ..LearnerGraphResult::default()
        }
    }

    fn listed(folders: Vec<PathBuf>) -> Vec<ListedRepo> {
        let listed = serde_json::json!([{"repo": API, "folders": folders}]);
        serde_json::from_value(listed).unwrap()
    }

    fn titles(query: &str, paths: &[&str], repos: &[ListedRepo]) -> Vec<String> {
        let nodes = found(paths).nodes.into_iter();
        let areas: Vec<PickedArea> = nodes.filter_map(area).collect();
        let rows = group(query, &areas, repos).map(|group| group.rows);
        rows.into_iter().flatten().map(|row| row.title).collect()
    }

    #[test]
    fn it_offers_a_tour_of_each_area_with_your_words() {
        let repos = listed(vec![PathBuf::from("/Users/example/api")]);
        let shown = titles("auth", &["auth/", "db/"], &repos);
        assert_eq!(shown, ["Take a 5-minute tour of api/auth"]);
        let many = ["a1", "a2", "a3", "a4", "a5", "a6"];
        assert_eq!(titles("a", &many, &repos).len(), ROWS_PER_GROUP);
    }

    #[test]
    fn a_repo_with_no_folder_has_no_tour() {
        assert!(titles("auth", &["auth/"], &listed(Vec::new())).is_empty());
        assert!(titles("auth", &["auth/"], &[]).is_empty());
    }

    #[test]
    fn it_asks_the_newest_words_when_the_last_answer_arrives() {
        let mut search = AreaSearch::default();
        search.want("a".to_string());
        assert_eq!(search.next_call().unwrap().search, "a");
        search.want("au".to_string());
        search.answer(Ok(found(&["old/"])));
        assert!(search.found().is_empty());
        assert_eq!(search.next_call().unwrap().search, "au");
        search.answer(Ok(found(&["auth/"])));
        assert_eq!(search.found().len(), 1);
        assert_eq!(search.next_call(), None);
    }
}
