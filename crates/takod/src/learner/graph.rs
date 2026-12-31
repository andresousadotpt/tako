use std::cmp::Reverse;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

use tako_protocol::learner::{
    Area, GraphLink, GraphNode, GraphShow, LearnerGraphResult, LinkIs, ShownAreas,
};
use tako_protocol::storage::RepoId;
use time::OffsetDateTime;

use super::concept_lines::by_concept;
use super::concepts::{Concepts, Key};
use super::folders::{Area as CodeArea, Areas, Shares, is_folder};
use super::imports::{self, CodeFile};
use super::level::{KNOWN_FROM, Standing};
use super::lines::Lines;
use super::logs::Logs;
use super::tags::{self, Tags};
use super::{Learner, count};

const MOST_AREAS_OF_ONE_OF_SEVERAL_REPOS: usize = 12;
const MOST_AREAS_OF_ONE_REPO: usize = 36;
const MOST_BRIDGES_IN_A_REPO: usize = 3;
const MOST_CONCEPTS: usize = 40;

pub struct RepoToDraw {
    pub repo: RepoId,
    pub lines: Arc<Lines>,
    pub folder: Option<PathBuf>,
    pub is_open: bool,
}

pub struct Wanted {
    pub show: GraphShow,
    pub search: String,
    pub a_week_ago: OffsetDateTime,
    pub your_notes: Vec<Area>,
    pub most_open: usize,
}

struct Drawn<'a> {
    own: &'a RepoToDraw,
    areas: Areas,
    tags: Tags,
}

struct Concept {
    name: String,
    keys: HashSet<Key>,
    level: u8,
    last_event: Option<OffsetDateTime>,
}

struct Tagged<'a> {
    drawn: &'a Drawn<'a>,
    path: &'a str,
    level: u8,
}

struct Bridge<'a> {
    concept: usize,
    known_in: &'a RepoId,
    to: &'a RepoId,
    path: &'a str,
}

#[derive(Default)]
struct Graph {
    nodes: Vec<GraphNode>,
    links: Vec<GraphLink>,
}

impl Drawn<'_> {
    fn of<'a>(own: &'a RepoToDraw, logs: &mut Logs, home: &std::path::Path) -> Drawn<'a> {
        let areas = Areas::of(logs.of_repo(&own.repo), &own.lines, |_| false);
        let mut tags = tags::read_or_none(home, &own.repo);
        tags.retain(|path, _| areas.has(path));
        Drawn { own, areas, tags }
    }

    fn rows(&self) -> Vec<(&str, &CodeArea)> {
        let mut rows = Vec::new();
        self.areas.one_row_per_level("", &mut rows);
        rows
    }

    fn rows_that_fit(&self, wanted: &Wanted) -> Vec<(&str, &CodeArea)> {
        if wanted.has_name(&self.own.repo.0) {
            return self.rows();
        }
        let is_the_highest = |path: &str| wanted.has_name(path) && !wanted.has_name(parent(path));
        let areas = self.areas.below("");
        areas.filter(|(path, _)| is_the_highest(path)).collect()
    }
}

impl Concept {
    fn of_each(concepts: &Concepts, logs: &Logs) -> Vec<Concept> {
        let each = by_concept(concepts, &logs.about_concepts()).into_iter();
        each.map(|own| Concept {
            level: Standing::of(&own.lines).level,
            last_event: own.lines.last().map(|happened| happened.at),
            name: own.name,
            keys: own.keys,
        })
        .collect()
    }

    fn is_tag_of(&self, tag: &str) -> bool {
        self.keys.contains(&Key::of(tag))
    }
}

impl Wanted {
    fn has_name(&self, name: &str) -> bool {
        name.to_lowercase().contains(&self.search)
    }

    fn repos_with_a_match<'a>(&self, repos: &'a [RepoToDraw]) -> Vec<&'a RepoToDraw> {
        if self.search.is_empty() {
            return repos.iter().collect();
        }
        let has_a_match = |own: &&RepoToDraw| {
            let mut paths = own.lines.on_the_map().map(|(path, _)| path);
            self.has_name(&own.repo.0) || paths.any(|path| self.has_name(path))
        };
        let found = repos.iter().filter(has_a_match);
        found.take(self.most_open).collect()
    }

    fn is_shown(&self, level: u8, last_event: Option<OffsetDateTime>, has_notes: bool) -> bool {
        match self.show {
            GraphShow::Everything => true,
            GraphShow::ChangedThisWeek => self.changed_this_week(last_event),
            GraphShow::AreasYouKnow => level >= KNOWN_FROM,
            GraphShow::WithYourNotes => has_notes,
        }
    }

    fn changed_this_week(&self, last_event: Option<OffsetDateTime>) -> bool {
        last_event.is_some_and(|at| at >= self.a_week_ago)
    }

    fn has_code_notes(&self, repo: &RepoId, path: &str) -> bool {
        let is_about = |area: &Area| match area {
            Area::Code {
                repo: own,
                path: about,
            } => own == repo && is_same_or_inside(about, path),
            Area::Concept { .. } => false,
        };
        self.your_notes.iter().any(is_about)
    }

    fn has_concept_notes(&self, concept: &Concept) -> bool {
        let is_about = |area: &Area| match area {
            Area::Concept { name } => concept.is_tag_of(name),
            Area::Code { .. } => false,
        };
        self.your_notes.iter().any(is_about)
    }

    fn concept_is_shown(&self, own: &Concept) -> bool {
        self.has_name(&own.name)
            && self.is_shown(own.level, own.last_event, self.has_concept_notes(own))
    }
}

impl Graph {
    fn add(&mut self, node: GraphNode) -> usize {
        self.nodes.push(node);
        self.nodes.len() - 1
    }

    fn link(&mut self, from: usize, to: usize, is: LinkIs) {
        let place = |index: usize| u32::try_from(index).unwrap_or(u32::MAX);
        self.links.push(GraphLink {
            from: place(from),
            to: place(to),
            is,
        });
    }

    fn node_of(&self, repo: &RepoId, file: &str) -> Option<usize> {
        self.nodes.iter().position(|node| match node {
            GraphNode::Code {
                repo: own, path, ..
            } => own == repo && is_same_or_inside(file, path),
            GraphNode::ClosedRepo { repo: own, .. } => own == repo,
            GraphNode::Concept { .. } => false,
        })
    }

    fn add_a_repo(&mut self, drawn: &Drawn, bridges: &[Bridge], wanted: &Wanted, most: usize) {
        let repo = &drawn.own.repo;
        if !drawn.own.is_open {
            self.add(GraphNode::ClosedRepo {
                repo: repo.clone(),
                known_percent: Shares::of(&drawn.areas).known_percent(),
                areas: count(drawn.rows().iter()),
            });
            return;
        }
        let to_bridge = bridges.iter().filter(|bridge| bridge.to == repo);
        let to_bridge: BTreeSet<&str> = to_bridge
            .map(|bridge| bridge.path)
            .take(MOST_BRIDGES_IN_A_REPO)
            .collect();
        let mut fitting: Vec<(&str, &CodeArea)> = drawn
            .rows_that_fit(wanted)
            .into_iter()
            .filter(|(path, area)| {
                let has_notes = wanted.has_code_notes(repo, path);
                wanted.is_shown(area.level(), area.last_event, has_notes)
            })
            .filter(|(path, _)| !to_bridge.contains(path))
            .collect();
        fitting.sort_by_key(|(path, area)| (Reverse(area.last_event), Reverse(area.lines), *path));
        fitting.truncate(most.saturating_sub(to_bridge.len()));
        for path in to_bridge {
            self.add_code(repo, path, 0);
        }
        for (path, area) in fitting {
            self.add_code(repo, path, area.level());
        }
    }

    fn add_code(&mut self, repo: &RepoId, path: &str, level: u8) {
        self.add(GraphNode::Code {
            repo: repo.clone(),
            path: path.to_string(),
            level,
        });
    }

    fn add_concepts(
        &mut self,
        concepts: &[Concept],
        drawn: &[Drawn],
        bridges: &[Bridge],
        wanted: &Wanted,
    ) {
        let mut shown: Vec<(usize, BTreeSet<usize>)> = Vec::new();
        for (index, concept) in concepts.iter().enumerate() {
            if !wanted.concept_is_shown(concept) {
                continue;
            }
            let tagged = tagged_with(concept, drawn);
            let is_recent = wanted.changed_this_week(concept.last_event);
            if tagged.is_empty() && !is_recent && wanted.search.is_empty() {
                continue;
            }
            let ends = tagged
                .iter()
                .filter_map(|own| self.node_of(&own.drawn.own.repo, own.path));
            shown.push((index, ends.collect()));
        }
        shown.sort_by_key(|(index, ends)| {
            (Reverse(ends.len()), Reverse(concepts[*index].last_event))
        });
        shown.truncate(MOST_CONCEPTS);
        for (index, ends) in shown {
            let own = &concepts[index];
            let node = self.add(GraphNode::Concept {
                name: own.name.clone(),
                level: own.level,
            });
            let bridge = bridges.iter().find(|bridge| bridge.concept == index);
            let bridge_end = bridge.and_then(|own| Some((self.node_of(own.to, own.path)?, own)));
            for end in ends {
                match bridge_end {
                    Some((bridged, bridge)) if bridged == end => {
                        let known_in = bridge.known_in.clone();
                        self.link(node, end, LinkIs::Bridge { known_in });
                    }
                    _ => self.link(node, end, LinkIs::Tag),
                }
            }
        }
    }

    fn add_imports(&mut self, repos: &[&RepoToDraw]) {
        for own in repos.iter().filter(|own| own.is_open) {
            let Some(folder) = &own.folder else {
                continue;
            };
            let nodes = self.nodes.iter().enumerate();
            let files: Vec<CodeFile> = nodes
                .filter_map(|(node, area)| match area {
                    GraphNode::Code { repo, path, .. } if *repo == own.repo => {
                        Some(CodeFile { node, path })
                    }
                    _ => None,
                })
                .collect();
            for (from, to) in imports::between(folder, &files) {
                self.link(from, to, LinkIs::Import);
            }
        }
    }
}

impl Learner {
    pub fn graph(
        &self,
        repos: &[RepoToDraw],
        wanted: &Wanted,
    ) -> std::io::Result<LearnerGraphResult> {
        let known = Concepts::read(&self.home)?;
        let repos = wanted.repos_with_a_match(repos);
        let (drawn, concepts) = {
            let mut logs = self.logs();
            let drawn: Vec<Drawn> = repos
                .iter()
                .map(|own| Drawn::of(own, &mut logs, &self.home))
                .collect();
            (drawn, Concept::of_each(&known, &logs))
        };
        let bridges = match wanted.show {
            GraphShow::Everything if wanted.search.is_empty() => bridges(&concepts, &drawn),
            _ => Vec::new(),
        };
        let most = if drawn.len() == 1 {
            MOST_AREAS_OF_ONE_REPO
        } else {
            MOST_AREAS_OF_ONE_OF_SEVERAL_REPOS
        };
        let mut graph = Graph::default();
        for own in &drawn {
            graph.add_a_repo(own, &bridges, wanted, most);
        }
        graph.add_concepts(&concepts, &drawn, &bridges, wanted);
        graph.add_imports(&repos);
        let shares = drawn.iter().map(|own| Shares::of(&own.areas));
        let shares = shares.fold(Shares::default(), Shares::with);
        let open = drawn.iter().filter(|own| own.own.is_open);
        Ok(LearnerGraphResult {
            known_percent: shares.known_percent(),
            concepts: count(concepts.iter()),
            open: open.map(|own| own.own.repo.clone()).collect(),
            shown: areas_that_fit(&concepts, &drawn, wanted),
            nodes: graph.nodes,
            links: graph.links,
            ..LearnerGraphResult::default()
        })
    }

    pub fn known_share(&self, repo: &RepoId, lines: &Lines) -> u8 {
        let mut logs = self.logs();
        Shares::in_log(logs.of_repo(repo), lines).known_percent()
    }

    pub fn newest_events(&self) -> HashMap<RepoId, OffsetDateTime> {
        let logs = self.logs();
        let newest = logs
            .repos
            .iter()
            .filter_map(|(repo, log)| Some((repo.clone(), log.newest()?)));
        newest.collect()
    }
}

fn tagged_with<'a>(concept: &Concept, drawn: &'a [Drawn<'a>]) -> Vec<Tagged<'a>> {
    let mut tagged = Vec::new();
    for own in drawn {
        let files = own.tags.iter();
        let files = files.filter(|(_, tags)| tags.iter().any(|tag| concept.is_tag_of(tag)));
        tagged.extend(files.map(|(path, _)| Tagged {
            drawn: own,
            path,
            level: own.areas.level_of(path),
        }));
    }
    tagged
}

fn bridges<'a>(concepts: &[Concept], drawn: &'a [Drawn<'a>]) -> Vec<Bridge<'a>> {
    let known = concepts.iter().enumerate();
    let known = known.filter(|(_, own)| own.level >= KNOWN_FROM);
    known
        .filter_map(|(concept, own)| {
            let tagged = tagged_with(own, drawn);
            let best = tagged.iter().filter(|own| own.level >= KNOWN_FROM);
            let best = best.max_by_key(|own| (own.level, Reverse(own.path)))?;
            let known_in = &best.drawn.own.repo;
            let never_read = tagged.iter().filter(|own| {
                own.level == 0 && own.drawn.own.is_open && own.drawn.own.repo != *known_in
            });
            let to = never_read.min_by_key(|own| (&own.drawn.own.repo, own.path))?;
            Some(Bridge {
                concept,
                known_in,
                to: &to.drawn.own.repo,
                path: to.path,
            })
        })
        .collect()
}

fn areas_that_fit(concepts: &[Concept], drawn: &[Drawn], wanted: &Wanted) -> ShownAreas {
    let mut shown = ShownAreas::default();
    let mut add = |level: u8, last_event, has_notes: bool| {
        shown.changed_this_week += u32::from(wanted.changed_this_week(last_event));
        shown.you_know += u32::from(level >= KNOWN_FROM);
        shown.with_your_notes += u32::from(has_notes);
    };
    for own in concepts {
        add(own.level, own.last_event, wanted.has_concept_notes(own));
    }
    for own in drawn {
        for (path, area) in own.rows() {
            let has_notes = wanted.has_code_notes(&own.own.repo, path);
            add(area.level(), area.last_event, has_notes);
        }
    }
    shown
}

fn parent(path: &str) -> &str {
    let inside = path.trim_end_matches('/');
    inside.rfind('/').map_or("", |slash| &path[..=slash])
}

fn is_same_or_inside(path: &str, area: &str) -> bool {
    if is_folder(area) {
        path.starts_with(area) || path == area.trim_end_matches('/')
    } else {
        path == area
    }
}

#[cfg(test)]
mod tests {
    use time::Duration;
    use time::macros::datetime;

    use tako_protocol::learner::{CountedLines, LearnerMapParams, MapSort};

    use super::*;
    use crate::learner::events::Outcome;
    use crate::learner::map::ReadyToDraw;
    use crate::learner::tags::NewTag;
    use crate::learner::test_events::{Story, sure};

    const START: OffsetDateTime = datetime!(2026-01-05 09:00 UTC);

    struct Setup {
        home: tempfile::TempDir,
        learner: Learner,
        repos: Vec<RepoToDraw>,
    }

    fn repo(name: &str) -> RepoId {
        RepoId(format!("github.com/acme/{name}"))
    }

    fn draw(name: &str, is_open: bool, files: &[(&str, u32)]) -> RepoToDraw {
        RepoToDraw {
            repo: repo(name),
            lines: Arc::new(Lines::with_counts(files)),
            folder: None,
            is_open,
        }
    }

    fn wanted(show: GraphShow, search: &str) -> Wanted {
        Wanted {
            show,
            search: search.to_string(),
            a_week_ago: START + Duration::hours(4),
            your_notes: vec![Area::Code {
                repo: repo("web"),
                path: "pages/home.tsx".to_string(),
            }],
            most_open: 6,
        }
    }

    impl Setup {
        fn new() -> Setup {
            let home = tempfile::tempdir().unwrap();
            let setup = Setup {
                learner: Learner::new(home.path()),
                home,
                repos: vec![
                    draw("sync", true, &[("src/client.ts", 90), ("src/queue.ts", 10)]),
                    draw(
                        "web",
                        true,
                        &[
                            ("lib/fetch.ts", 40),
                            ("lib/net.ts", 5),
                            ("pages/home.tsx", 60),
                        ],
                    ),
                    draw("api", false, &[("jobs/worker.ts", 80), ("jobs/old.ts", 20)]),
                ],
            };
            setup.know("sync", "src/client.ts", "Retries", 5);
            setup.know("api", "jobs/worker.ts", "Caching", 1);
            setup.tag(
                "Retries",
                &[
                    ("sync", "src/client.ts"),
                    ("web", "lib/fetch.ts"),
                    ("api", "jobs/old.ts"),
                ],
            );
            setup.tag(
                "Caching",
                &[("api", "jobs/worker.ts"), ("web", "lib/gone.ts")],
            );
            setup
        }

        fn know(&self, name: &str, file: &str, concept: &str, times: usize) {
            let mut story = Story::starts(START).in_files(&[file]);
            for _ in 0..times {
                story = story.next_task().then(sure(Outcome::Right));
            }
            for happened in &story.events {
                let mut event = happened.event.clone();
                event.concepts = vec![concept.to_string()];
                self.learner.append(Some(&repo(name)), event).unwrap();
            }
        }

        fn tag(&self, name: &str, files: &[(&str, &str)]) {
            let files = files.iter();
            let new = NewTag {
                name: name.to_string(),
                about: String::new(),
                files: files
                    .map(|(own, path)| (repo(own), path.to_string()))
                    .collect(),
            };
            self.learner.tag(&new).unwrap();
        }

        fn graph(&self, show: GraphShow, search: &str) -> LearnerGraphResult {
            self.learner
                .graph(&self.repos, &wanted(show, search))
                .unwrap()
        }
    }

    fn name_of(node: &GraphNode) -> String {
        match node {
            GraphNode::Concept { name, level } => format!("{name} {level}"),
            GraphNode::Code { repo, path, level } => {
                let name = repo.0.rsplit('/').next().unwrap();
                format!("{name}:{path} {level}")
            }
            GraphNode::ClosedRepo {
                repo,
                known_percent,
                areas,
            } => {
                let name = repo.0.rsplit('/').next().unwrap();
                format!("{name} {known_percent}% {areas}")
            }
        }
    }

    fn names(graph: &LearnerGraphResult) -> Vec<String> {
        graph.nodes.iter().map(name_of).collect()
    }

    fn links(graph: &LearnerGraphResult) -> Vec<(String, String, LinkIs)> {
        let name = |index: u32| name_of(&graph.nodes[index as usize]);
        let links = graph.links.iter();
        links
            .map(|link| (name(link.from), name(link.to), link.is.clone()))
            .collect()
    }

    #[test]
    fn a_bridge_goes_from_what_you_know_to_code_you_never_read() {
        let graph = Setup::new().graph(GraphShow::Everything, "");
        assert_eq!(
            names(&graph),
            [
                "sync:src/client.ts 5",
                "sync:src/queue.ts 0",
                "web:lib/fetch.ts 0",
                "web:pages/ 0",
                "web:lib/ 0",
                "api 0% 2",
                "Retries 5",
                "Caching 1",
            ]
        );
        let link = |from: &str, to: &str, is| (from.to_string(), to.to_string(), is);
        let bridge = LinkIs::Bridge {
            known_in: repo("sync"),
        };
        assert_eq!(
            links(&graph),
            [
                link("Retries 5", "sync:src/client.ts 5", LinkIs::Tag),
                link("Retries 5", "web:lib/fetch.ts 0", bridge),
                link("Retries 5", "api 0% 2", LinkIs::Tag),
                link("Caching 1", "api 0% 2", LinkIs::Tag),
            ]
        );
        assert_eq!(graph.open, [repo("sync"), repo("web")]);
        assert_eq!((graph.concepts, graph.known_percent), (2, 29));
    }

    #[test]
    fn a_filter_shows_only_the_areas_that_fit() {
        let setup = Setup::new();
        let known = setup.graph(GraphShow::AreasYouKnow, "");
        assert_eq!(
            names(&known),
            ["sync:src/client.ts 5", "api 0% 2", "Retries 5"]
        );
        let changed = setup.graph(GraphShow::ChangedThisWeek, "");
        assert_eq!(
            names(&changed),
            ["sync:src/client.ts 5", "api 0% 2", "Retries 5"]
        );
        let noted = setup.graph(GraphShow::WithYourNotes, "");
        assert_eq!(names(&noted), ["web:pages/ 0", "api 0% 2"]);
        let shown = ShownAreas {
            changed_this_week: 2,
            you_know: 2,
            with_your_notes: 1,
        };
        assert_eq!(known.shown, shown);
    }

    #[test]
    fn a_search_finds_repos_areas_and_concepts() {
        let setup = Setup::new();
        assert_eq!(
            names(&setup.graph(GraphShow::Everything, "queue")),
            ["sync:src/queue.ts 0"]
        );
        assert_eq!(
            names(&setup.graph(GraphShow::Everything, "retr")),
            ["Retries 5"]
        );
        let repo_name = setup.graph(GraphShow::Everything, "acme/web");
        assert_eq!(names(&repo_name).len(), 2);
        let in_the_fog = setup.graph(GraphShow::Everything, "home.tsx");
        assert_eq!(names(&in_the_fog), ["web:pages/home.tsx 0"]);
        let folder = setup.graph(GraphShow::Everything, "src");
        assert_eq!(names(&folder), ["sync:src/ 4"]);
        let nothing = setup.graph(GraphShow::Everything, "kafka");
        assert!(nothing.nodes.is_empty());
    }

    #[test]
    fn one_repo_shows_more_of_its_areas() {
        let paths: Vec<String> = (0..50).map(|own| format!("{own:02}.ts")).collect();
        let files: Vec<(&str, u32)> = paths.iter().map(|path| (path.as_str(), 3)).collect();
        let mut setup = Setup::new();
        setup.repos.push(draw("big", true, &files));
        let of_big = |graph: &LearnerGraphResult| {
            let names = names(graph);
            names.iter().filter(|name| name.starts_with("big:")).count()
        };
        assert_eq!(of_big(&setup.graph(GraphShow::Everything, "")), 12);
        setup.repos = vec![draw("big", true, &files)];
        assert_eq!(of_big(&setup.graph(GraphShow::Everything, "")), 36);
    }

    #[test]
    fn a_broken_concepts_file_says_so() {
        let setup = Setup::new();
        std::fs::write(Concepts::file(setup.home.path()), "{ concepts:").unwrap();
        let graph = setup
            .learner
            .graph(&setup.repos, &wanted(GraphShow::Everything, ""));
        assert!(graph.is_err());
    }

    #[test]
    #[ignore = "measures the speed: run it in a release build"]
    fn a_hundred_repos_and_a_hundred_thousand_events() {
        const REPOS: usize = 128;
        const FILES: usize = 2_000;
        const EVENTS: usize = 100_000;
        let home = tempfile::tempdir().unwrap();
        let path = |file: usize| format!("src/part-{}/file-{file}.ts", file % 40);
        let files: Vec<(String, u32)> = (0..FILES).map(|file| (path(file), 90)).collect();
        let files: Vec<(&str, u32)> = files
            .iter()
            .map(|(path, lines)| (&**path, *lines))
            .collect();
        let story = Story::starts(START).then(sure(Outcome::Right));
        let learner = Learner::new(home.path());
        for number in 0..EVENTS {
            let mut event = story.events[0].event.clone();
            event.files = vec![path(number % FILES)];
            event.concepts = vec![format!("Concept {}", number % 200)];
            let repo = repo(&format!("repo-{}", number % REPOS));
            learner.append(Some(&repo), event).unwrap();
        }
        let names: Vec<String> = (0..REPOS).map(|repo| format!("repo-{repo}")).collect();
        let repos = names.iter().enumerate();
        let repos: Vec<RepoToDraw> = repos
            .map(|(place, name)| draw(name, place < 2, &files))
            .collect();
        for concept in 0..200 {
            let new = NewTag {
                name: format!("Concept {concept}"),
                about: String::new(),
                files: vec![
                    (repo("repo-0"), path(concept)),
                    (repo("repo-1"), path(concept)),
                ],
            };
            learner.tag(&new).unwrap();
        }
        let learner = Learner::new(home.path());
        let started = std::time::Instant::now();
        learner.read_the_logs();
        println!("reads the logs in {:?}", started.elapsed());
        for (what, drawn, search) in [
            ("this month", &repos[..10], ""),
            ("a search", &repos[..], "file-19"),
        ] {
            let started = std::time::Instant::now();
            let graph = learner
                .graph(drawn, &wanted(GraphShow::Everything, search))
                .unwrap();
            let nodes = graph.nodes.len();
            println!("{what}: {nodes} nodes in {:?}", started.elapsed());
        }
        let started = std::time::Instant::now();
        let shares = repos
            .iter()
            .map(|own| learner.known_share(&own.repo, &own.lines));
        let known = shares.filter(|share| *share > 0).count();
        println!("{known} repos you know in {:?}", started.elapsed());
        let params = LearnerMapParams {
            repo: repo("repo-0"),
            folder: "src/".to_string(),
            filter: String::new(),
            sort: MapSort::KnownLeast,
        };
        let ready = ReadyToDraw {
            counted: CountedLines::Counted,
            lines: &repos[0].lines,
            high_stakes: &[],
        };
        let started = std::time::Instant::now();
        let map = learner.map(&params, ready);
        println!(
            "the map: {} boxes in {:?}",
            map.boxes.len(),
            started.elapsed()
        );
    }
}
