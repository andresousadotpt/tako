use std::fs;
use std::thread;
use std::time::{Duration, Instant};

use tako_integration::WAIT;
use tako_integration::arms::rpc_error;
use tako_integration::git::git;
use tako_integration::loops::{Actor, LoopTest, turn};
use tako_protocol::learner::{
    Area, CountedLines, GraphNode, LearnerGraphParams, LearnerGraphResult, LearnerKnowParams,
    LearnerMapParams, LearnerMapResult, MapSort, WhyItMoved,
};
use tako_protocol::storage::RepoId;

const FAKE_AGENT: &str = env!("CARGO_BIN_EXE_fake-agent");
const SHIP: &str =
    "name: ship\nintent: feature\nstages:\n    - stage: write\n      arms: [writer]\n";
const POLL: Duration = Duration::from_millis(20);
const CLIENT: &str = "src/sync/client.ts";

struct Setup {
    test: LoopTest,
    repo: RepoId,
}

fn until<T>(what: &str, ask: impl Fn() -> Option<T>) -> T {
    let started = Instant::now();
    loop {
        if let Some(found) = ask() {
            return found;
        }
        assert!(started.elapsed() < WAIT, "{what} took too long");
        thread::sleep(POLL);
    }
}

impl Setup {
    fn new() -> Setup {
        let done = turn("", "Done.");
        let writer = Actor {
            name: "writer",
            fields: "tools: [read]",
            turns: &done,
        };
        let test = LoopTest::prepare(FAKE_AGENT, SHIP, &[writer]);
        fs::create_dir_all(test.repo.path().join("src/sync")).unwrap();
        fs::write(test.repo.path().join(CLIENT), "one\ntwo\nthree\n").unwrap();
        fs::write(test.repo.path().join("Cargo.lock"), "a lot\n".repeat(500)).unwrap();
        let setup = Setup {
            repo: until("the repo's ID", || {
                Some(test.arms.app.list_repos().unwrap().repos.pop()?.repo)
            }),
            test,
        };
        setup.commit("add a client");
        setup
    }

    fn commit(&self, message: &str) {
        let folder = self.test.repo.path();
        git(folder, &["add", "--all"]);
        git(folder, &["commit", "--quiet", "--message", message]);
    }

    fn map(&self, folder: &str) -> LearnerMapResult {
        let params = LearnerMapParams {
            repo: self.repo.clone(),
            folder: folder.to_string(),
            filter: String::new(),
            sort: MapSort::Path,
        };
        self.test.arms.app.learner_map(&params).unwrap()
    }

    fn map_with(&self, folder: &str, path: &str) -> LearnerMapResult {
        until(path, || {
            let map = self.map(folder);
            let has_it = map.boxes.iter().any(|own| own.path == path);
            (map.counted == CountedLines::Counted && has_it).then_some(map)
        })
    }

    fn know(&self, path: &str) {
        let params = LearnerKnowParams {
            repo: self.repo.clone(),
            path: path.to_string(),
            undo: false,
        };
        self.test.arms.app.learner_know(&params).unwrap();
    }

    fn graph(&self, params: &LearnerGraphParams) -> LearnerGraphResult {
        self.test.arms.app.learner_graph(params).unwrap()
    }
}

fn codes(graph: &LearnerGraphResult) -> Vec<(&str, u8)> {
    let nodes = graph.nodes.iter();
    nodes
        .filter_map(|node| match node {
            GraphNode::Code { path, level, .. } => Some((path.as_str(), *level)),
            _ => None,
        })
        .collect()
}

#[test]
fn the_map_counts_the_lines_of_the_newest_commit() {
    let setup = Setup::new();
    let map = setup.map_with("", "src/");
    let paths: Vec<&str> = map.boxes.iter().map(|own| own.path.as_str()).collect();
    assert_eq!(paths, ["src/", "README.md"]);
    assert_eq!((map.boxes[0].lines, map.boxes[0].files), (3, 1));
    assert_eq!(map.known_percent, 0);

    setup.know(CLIENT);
    let map = setup.map("src/");
    assert_eq!(map.boxes[0].level, 4);
    assert!(map.known_percent > 50, "{map:?}");
}

#[test]
fn a_file_that_moves_keeps_what_you_know() {
    let setup = Setup::new();
    setup.map_with("", "src/");
    setup.know(CLIENT);
    let folder = setup.test.repo.path();
    fs::create_dir_all(folder.join("lib")).unwrap();
    git(folder, &["mv", CLIENT, "lib/client.ts"]);
    setup.commit("move the client");
    let map = setup.map_with("", "lib/");
    assert_eq!(map.boxes[0].path, "lib/");
    until("the level of the moved file", || {
        (setup.map("lib/").boxes[0].level == 4).then_some(())
    });
}

#[test]
fn the_graph_shows_the_repo_and_the_replay_shows_what_moved() {
    let setup = Setup::new();
    setup.map_with("", "src/");
    setup.know(CLIENT);
    let everything = LearnerGraphParams::default();
    let graph = setup.graph(&everything);
    assert_eq!(codes(&graph)[0], ("src/", 4));
    assert_eq!((graph.repos, graph.worked_on, graph.concepts), (1, 1, 0));
    assert_eq!(graph.open, std::slice::from_ref(&setup.repo));

    let nothing = setup.graph(&LearnerGraphParams {
        search: "kafka".to_string(),
        ..everything
    });
    assert!(nothing.nodes.is_empty());

    let steps = setup.test.arms.app.learner_replay().unwrap().steps;
    assert_eq!(steps.len(), 1);
    assert_eq!(steps[0].why, WhyItMoved::YouKnow);
    let client = Area::Code {
        repo: setup.repo.clone(),
        path: CLIENT.to_string(),
    };
    assert_eq!(steps[0].moved[0].area, client);

    let listed = setup.test.arms.app.learner_repos().unwrap().repos;
    assert!(listed[0].this_month);
    assert!(listed[0].known_percent.unwrap() > 50);
}

#[test]
fn a_concepts_file_that_breaks_shows_its_place() {
    let setup = Setup::new();
    let learner = setup.test.home.path().join("learner");
    fs::create_dir_all(&learner).unwrap();
    fs::write(learner.join("concepts.json"), "{\n    concepts:\n").unwrap();
    let error = setup
        .test
        .arms
        .app
        .learner_graph(&LearnerGraphParams::default());
    let error = rpc_error(error).message;
    assert!(error.contains("learner/concepts.json"), "{error}");
    assert!(error.contains("line 2"), "{error}");
}
