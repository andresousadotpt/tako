mod card;
mod controls;
mod drawing;
mod layout;
mod replay;
mod view;

use std::cell::Cell;
use std::collections::HashSet;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{App, AppContext, Context, Entity, Pixels, Point, Subscription, Task, Window};
use gpui_component::input::{InputEvent, InputState};
use tako_protocol::CallError;
use tako_protocol::learner::{
    Area, GraphLink, GraphNode, GraphShow, LearnerAreaResult, LearnerGraphParams,
    LearnerGraphResult, LearnerMapParams, LinkIs, MapSort, WorkedOn,
};
use tako_protocol::storage::RepoId;

use self::drawing::Camera;
use self::layout::{Known, Layout, NodeId};
use self::replay::Replay;
use self::view::above_the_tools;
use super::{BrainMap, Part, View};
use crate::labels::brain_map as labels;

const MOST_OPEN: usize = 6;
const FIRST_CANVAS: (f32, f32) = (760., 560.);

pub(super) struct Graph {
    pub worked_on: WorkedOn,
    pub show: GraphShow,
    search: Entity<InputState>,
    open: Option<Vec<RepoId>>,
    drawn: Part<Drawn>,
    known: Known,
    pub picked: Option<PickedConcept>,
    later: HashSet<Bridge>,
    has_imports: bool,
    camera: Camera,
    canvas: (f32, f32),
    placed_in: (f32, f32),
    corner: Rc<Cell<Point<Pixels>>>,
    replay: Option<Replay>,
    reading: Task<()>,
    placing: Task<()>,
    looking: Task<()>,
    replaying: Task<()>,
    _typed: Subscription,
}

struct Drawn {
    graph: Arc<LearnerGraphResult>,
    layout: Layout,
}

pub(super) struct PickedConcept {
    name: String,
    known: Option<LearnerAreaResult>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct Bridge {
    concept: String,
    known_in: RepoId,
    repo: RepoId,
    path: String,
}

impl Drawn {
    fn bridge_of(&self, link: &GraphLink) -> Option<Bridge> {
        let LinkIs::Bridge { known_in } = &link.is else {
            return None;
        };
        let nodes = &self.graph.nodes;
        let ends = (nodes.get(link.from as usize)?, nodes.get(link.to as usize)?);
        let (GraphNode::Concept { name, .. }, GraphNode::Code { repo, path, .. }) = ends else {
            return None;
        };
        Some(Bridge {
            concept: name.clone(),
            known_in: known_in.clone(),
            repo: repo.clone(),
            path: path.clone(),
        })
    }
}

impl Graph {
    pub fn new(window: &mut Window, cx: &mut Context<BrainMap>) -> Graph {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder(labels::SEARCH));
        let typed = cx.subscribe(&search, |page, _, event, cx| {
            if matches!(event, InputEvent::Change) {
                page.graph.camera = Camera::default();
                page.graph.picked = None;
                page.read_the_graph(cx);
            }
        });
        Graph {
            worked_on: WorkedOn::default(),
            show: GraphShow::default(),
            search,
            open: None,
            drawn: Part::NotRead,
            known: Known::new(),
            picked: None,
            later: HashSet::new(),
            has_imports: true,
            camera: Camera::default(),
            canvas: FIRST_CANVAS,
            placed_in: FIRST_CANVAS,
            corner: Rc::default(),
            replay: None,
            reading: Task::ready(()),
            placing: Task::ready(()),
            looking: Task::ready(()),
            replaying: Task::ready(()),
            _typed: typed,
        }
    }

    pub fn start_over(&mut self) {
        self.drawn = Part::NotRead;
        self.known.clear();
        self.picked = None;
        self.camera = Camera::default();
        self.stop_the_replay();
    }

    fn typed(&self, cx: &App) -> String {
        self.search.read(cx).value().trim().to_string()
    }

    pub fn drawn(&self) -> Option<&LearnerGraphResult> {
        self.drawn.read().map(|drawn| drawn.graph.as_ref())
    }

    fn waiting_bridge(&self, drawn: &Drawn, link: &GraphLink) -> Option<Bridge> {
        let bridge = drawn.bridge_of(link)?;
        (!self.later.contains(&bridge)).then_some(bridge)
    }

    fn bridge_of_the_picked(&self) -> Option<Bridge> {
        let picked = self.picked.as_ref()?;
        let drawn = self.drawn.read()?;
        let mut links = drawn.graph.links.iter();
        links.find_map(|link| {
            let bridge = self.waiting_bridge(drawn, link)?;
            (bridge.concept == picked.name).then_some(bridge)
        })
    }
}

impl BrainMap {
    pub(super) fn read_the_graph(&mut self, cx: &mut Context<BrainMap>) {
        if self.view != View::Graph {
            return;
        }
        let params = LearnerGraphParams {
            repo: self.repo.clone(),
            worked_on: self.graph.worked_on,
            show: self.graph.show,
            search: self.graph.typed(cx),
            open: self.graph.open.clone(),
        };
        let reading = self
            .connection
            .update(cx, |connection, cx| connection.learner_graph(params, cx));
        let canvas = self.graph.canvas;
        self.graph.placed_in = canvas;
        let known = self.graph.known.clone();
        self.graph.reading = cx.spawn(async move |page, cx| {
            let drawn = match reading.await {
                Ok(graph) => {
                    let placing = cx.background_spawn(async move {
                        let layout = layout::place(&graph, above_the_tools(canvas), &known);
                        let graph = Arc::new(graph);
                        Drawn { graph, layout }
                    });
                    Part::Read(placing.await)
                }
                Err(CallError::Closed) => return,
                Err(error) => Part::Failed(error.to_string()),
            };
            page.update(cx, |page, cx| page.show_the_graph(drawn, cx))
                .ok();
        });
    }

    fn show_the_graph(&mut self, drawn: Part<Drawn>, cx: &mut Context<BrainMap>) {
        if let Part::Read(drawn) = &drawn {
            let ids = drawn.graph.nodes.iter().map(NodeId::of);
            let spots = drawn.layout.spots.iter().copied();
            self.graph.known.extend(ids.zip(spots));
        }
        self.graph.drawn = drawn;
        if let Some(picked) = &self.graph.picked {
            self.pick_a_concept(picked.name.clone(), cx);
        }
        cx.notify();
    }

    fn pick_a_node(&mut self, node: &GraphNode, cx: &mut Context<BrainMap>) {
        match node {
            GraphNode::Concept { name, .. } => self.pick_a_concept(name.clone(), cx),
            GraphNode::Code { repo, path, .. } => self.pick_the_code(repo.clone(), path, cx),
            GraphNode::ClosedRepo { repo, .. } => self.open_the_repo(repo.clone(), cx),
        }
    }

    fn pick_a_concept(&mut self, name: String, cx: &mut Context<BrainMap>) {
        let is_new = |picked: &PickedConcept| picked.name != name;
        if self.graph.picked.as_ref().is_none_or(is_new) {
            self.graph.picked = Some(PickedConcept {
                name: name.clone(),
                known: None,
            });
        }
        self.area.picked = None;
        let area = Area::Concept { name: name.clone() };
        let looking = self
            .connection
            .update(cx, |connection, cx| connection.learner_area(area, cx));
        self.graph.looking = cx.spawn(async move |page, cx| {
            let Ok(known) = looking.await else { return };
            page.update(cx, |page, cx| {
                let picked = page.graph.picked.as_mut();
                if let Some(picked) = picked.filter(|picked| picked.name == name) {
                    picked.known = Some(known);
                    cx.notify();
                }
            })
            .ok();
        });
        cx.notify();
    }

    fn pick_the_code(&mut self, repo: RepoId, path: &str, cx: &mut Context<BrainMap>) {
        let path = path.to_string();
        let params = LearnerMapParams {
            repo: repo.clone(),
            folder: folder_around(&path),
            filter: String::new(),
            sort: MapSort::Path,
        };
        let params = LearnerMapParams {
            filter: path[params.folder.len()..].to_string(),
            ..params
        };
        let looking = self
            .connection
            .update(cx, |connection, cx| connection.learner_map(params, cx));
        self.graph.looking = cx.spawn(async move |page, cx| {
            let Ok(map) = looking.await else { return };
            let mut areas = map.boxes.into_iter().chain(map.rows);
            let Some(area) = areas.find(|area| area.path == path) else {
                return;
            };
            page.update(cx, |page, cx| {
                page.graph.picked = None;
                page.pick_the_area(repo, area, cx);
            })
            .ok();
        });
    }

    fn open_the_repo(&mut self, repo: RepoId, cx: &mut Context<BrainMap>) {
        let now = self.graph.drawn().map(|graph| graph.open.clone());
        let mut open = now.unwrap_or_default();
        open.push(repo);
        let oldest = open.len().saturating_sub(MOST_OPEN);
        self.graph.open = Some(open.split_off(oldest));
        self.graph.camera = Camera::default();
        self.read_the_graph(cx);
    }

    pub(super) fn show_repos_of(&mut self, worked_on: WorkedOn, cx: &mut Context<BrainMap>) {
        self.graph.worked_on = worked_on;
        self.graph.open = None;
        self.show_another_part(cx);
    }

    pub(super) fn show_only(&mut self, show: GraphShow, cx: &mut Context<BrainMap>) {
        self.graph.show = show;
        self.show_another_part(cx);
    }

    fn show_another_part(&mut self, cx: &mut Context<BrainMap>) {
        self.graph.camera = Camera::default();
        self.read_the_graph(cx);
        cx.notify();
    }

    fn fit_into(&mut self, canvas: (f32, f32), cx: &mut Context<BrainMap>) {
        self.graph.canvas = canvas;
        let Some(drawn) = self.graph.drawn.read() else {
            return;
        };
        if self.graph.placed_in == canvas {
            return;
        }
        self.graph.placed_in = canvas;
        let graph = drawn.graph.clone();
        self.graph.placing = cx.spawn(async move |page, cx| {
            let placing = cx.background_spawn(async move {
                let layout = layout::place(&graph, above_the_tools(canvas), &Known::new());
                Drawn { graph, layout }
            });
            let drawn = placing.await;
            page.update(cx, |page, cx| page.show_the_graph(Part::Read(drawn), cx))
                .ok();
        });
    }

    fn put_off(&mut self, bridge: Bridge, cx: &mut Context<BrainMap>) {
        self.graph.later.insert(bridge);
        cx.notify();
    }

    fn show_or_hide_imports(&mut self, cx: &mut Context<BrainMap>) {
        self.graph.has_imports = !self.graph.has_imports;
        cx.notify();
    }

    pub(super) fn step_back(&mut self, window: &mut Window, cx: &mut Context<BrainMap>) -> bool {
        if self.view != View::Graph {
            return false;
        }
        if self.graph.stop_the_replay() {
            cx.notify();
            return true;
        }
        if self.graph.typed(cx).is_empty() {
            return false;
        }
        let search = self.graph.search.clone();
        search.update(cx, |search, cx| search.set_value("", window, cx));
        self.show_another_part(cx);
        true
    }

    #[cfg(test)]
    pub fn pick_the_concept(&mut self, name: &str, cx: &mut Context<BrainMap>) {
        self.pick_a_concept(name.to_string(), cx);
    }

    #[cfg(test)]
    pub fn search_the_graph(
        &mut self,
        text: &str,
        window: &mut Window,
        cx: &mut Context<BrainMap>,
    ) {
        let search = self.graph.search.clone();
        let text = text.to_string();
        search.update(cx, |search, cx| search.set_value(text, window, cx));
        self.show_another_part(cx);
    }

    #[cfg(test)]
    pub fn play_the_week(&mut self, cx: &mut Context<BrainMap>) {
        self.start_or_stop_the_replay(cx);
    }
}

fn folder_around(path: &str) -> String {
    let inside = path.trim_end_matches('/');
    let end = inside.rfind('/').map_or(0, |slash| slash + 1);
    path[..end].to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_folder_around_a_path() {
        assert_eq!(folder_around("src/sync/queue.ts"), "src/sync/");
        assert_eq!(folder_around("src/sync/"), "src/");
        assert_eq!(folder_around("README.md"), "");
    }
}
