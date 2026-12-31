use std::collections::HashMap;

use fjadra::{Collide, Link, Node, PositionX, PositionY, SimulationBuilder};
use tako_protocol::learner::{GraphLink, GraphNode, LearnerGraphResult};
use tako_protocol::storage::RepoId;

const EDGE: f32 = 20.;
const CELL: (f32, f32) = (120., 74.);
const NARROWEST_REPO: f32 = 270.;
const LOWEST_REPO: f32 = 190.;
const REPO_TITLE: f32 = 40.;
const BETWEEN_REPOS: f32 = 120.;
const MOST_REPOS_IN_A_ROW: usize = 3;
const CONCEPT: (f32, f32) = (132., 78.);
const AROUND_A_CONCEPT: f64 = 58.;
const LOWEST_BAND: f32 = 190.;
const CLOSED: (f32, f32) = (210., 54.);
const NAMES: f32 = 300.;
const ABOVE_THE_FOOT: f32 = 16.;
const ROUNDS: usize = 12;
const CLOSEST_CONCEPTS: f32 = 66.;
const MOST_PUSHES: usize = 400;
const TICKS_IN_A_ROUND: usize = 25;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum NodeId {
    Concept(String),
    Code(RepoId, String),
    ClosedRepo(RepoId),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spot {
    pub x: f32,
    pub y: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frame {
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Layout {
    pub width: f32,
    pub height: f32,
    pub spots: Vec<Spot>,
    pub repos: Vec<(RepoId, Frame)>,
    pub band: f32,
    pub names: f32,
}

pub type Known = HashMap<NodeId, Spot>;

impl NodeId {
    pub fn of(node: &GraphNode) -> NodeId {
        match node {
            GraphNode::Concept { name, .. } => NodeId::Concept(name.clone()),
            GraphNode::Code { repo, path, .. } => NodeId::Code(repo.clone(), path.clone()),
            GraphNode::ClosedRepo { repo, .. } => NodeId::ClosedRepo(repo.clone()),
        }
    }
}

struct Repo {
    repo: RepoId,
    nodes: Vec<usize>,
    columns: usize,
    width: f32,
    height: f32,
}

impl Repo {
    fn of(repo: RepoId, nodes: Vec<usize>) -> Repo {
        let columns = (nodes.len() as f32 * 0.8).sqrt().ceil().max(2.) as usize;
        let rows = nodes.len().div_ceil(columns);
        Repo {
            width: (columns as f32 * CELL.0 + 30.).max(NARROWEST_REPO),
            height: (rows as f32 * CELL.1 + REPO_TITLE + 24.).max(LOWEST_REPO),
            repo,
            nodes,
            columns,
        }
    }

    fn spot(&self, place: usize, frame: Frame) -> Spot {
        let (column, row) = (place % self.columns, place / self.columns);
        let is_odd = column % 2 == 1;
        let column_width = (frame.width - 30.) / self.columns as f32;
        let down = if is_odd { CELL.1 * 0.36 } else { 0. };
        Spot {
            x: frame.left + 15. + (column as f32 + 0.5) * column_width,
            y: frame.top + REPO_TITLE + 24. + row as f32 * CELL.1 + down,
        }
    }
}

pub fn place(graph: &LearnerGraphResult, canvas: (f32, f32), known: &Known) -> Layout {
    let repos = open_repos(graph);
    let (above, below) = in_two_rows(&repos);
    let width = [&above, &below].map(|row| width_of(row));
    let width = width.into_iter().fold(canvas.0, f32::max);
    let height = canvas.1 * width / canvas.0;
    let concepts: Vec<usize> = all(graph, |node| matches!(node, GraphNode::Concept { .. }));
    let closed: Vec<usize> = all(graph, |node| matches!(node, GraphNode::ClosedRepo { .. }));
    let has_names = !graph.other_repos.is_empty() || graph.more_repos > 0;
    let foot = height_of_the_foot(closed.len(), has_names, width);
    let above_height = height_of(&above);
    let below_height = height_of(&below);
    let around = EDGE + above_height + below_height + foot;
    let in_a_row = ((width - 2. * EDGE) / CONCEPT.0).floor().max(1.);
    let needed = (concepts.len() as f32 / in_a_row * 1.5).ceil() * CONCEPT.1;
    let band = needed.max(LOWEST_BAND).max(height - around);
    let mut layout = Layout {
        width,
        height: around + band,
        spots: vec![Spot { x: 0., y: 0. }; graph.nodes.len()],
        repos: Vec::new(),
        band: EDGE + above_height,
        names: around + band - foot + ABOVE_THE_FOOT,
    };
    layout.put_repos(&above, EDGE);
    layout.put_repos(&below, layout.band + band);
    layout.put_closed(&closed, has_names);
    let within = Frame {
        left: EDGE,
        top: layout.band,
        width: width - 2. * EDGE,
        height: band,
    };
    layout.settle(graph, &concepts, within, known);
    layout
}

fn all(graph: &LearnerGraphResult, is_wanted: impl Fn(&GraphNode) -> bool) -> Vec<usize> {
    let nodes = graph.nodes.iter().enumerate();
    nodes
        .filter(|(_, node)| is_wanted(node))
        .map(|(index, _)| index)
        .collect()
}

fn open_repos(graph: &LearnerGraphResult) -> Vec<Repo> {
    let repos = graph.open.iter().map(|open| {
        let is_in_it =
            |node: &GraphNode| matches!(node, GraphNode::Code { repo, .. } if repo == open);
        Repo::of(open.clone(), all(graph, is_in_it))
    });
    repos.filter(|repo| !repo.nodes.is_empty()).collect()
}

fn in_two_rows(repos: &[Repo]) -> (Vec<&Repo>, Vec<&Repo>) {
    let above = match repos.len() {
        0..=2 => repos.len(),
        count => count.div_ceil(2).min(MOST_REPOS_IN_A_ROW),
    };
    let (above, below) = repos.split_at(above);
    (above.iter().collect(), below.iter().collect())
}

fn width_of(row: &[&Repo]) -> f32 {
    let repos: f32 = row.iter().map(|repo| repo.width).sum();
    let between = row.len().saturating_sub(1) as f32 * BETWEEN_REPOS;
    repos + between + 2. * EDGE
}

fn height_of(row: &[&Repo]) -> f32 {
    row.iter().map(|repo| repo.height).fold(0., f32::max)
}

fn closed_in_a_row(width: f32, has_names: bool) -> usize {
    let names = if has_names { NAMES } else { 0. };
    let room = width - 2. * EDGE - names;
    ((room / CLOSED.0).floor() as usize).max(1)
}

fn height_of_the_foot(closed: usize, has_names: bool, width: f32) -> f32 {
    let rows = closed.div_ceil(closed_in_a_row(width, has_names));
    let names = if has_names { CLOSED.1 } else { 0. };
    match (rows as f32 * (CLOSED.1 + 8.)).max(names) {
        0. => 0.,
        foot => foot + ABOVE_THE_FOOT,
    }
}

impl Layout {
    pub fn beside_the_repos(&self, gap: f32, needed: f32) -> Spot {
        let ends = self.repos.iter().map(|(_, frame)| frame.left + frame.width);
        let end = ends.fold(0., f32::max) + gap;
        if end + needed <= self.width {
            Spot {
                x: end,
                y: EDGE + REPO_TITLE,
            }
        } else {
            Spot {
                x: EDGE + gap,
                y: self.band + REPO_TITLE,
            }
        }
    }

    fn put_repos(&mut self, row: &[&Repo], top: f32) {
        let repos: f32 = row.iter().map(|repo| repo.width).sum();
        let gaps = row.len().saturating_sub(1).max(1) as f32;
        let gap = (self.width - 2. * EDGE - repos) / gaps;
        let mut left = EDGE;
        for repo in row {
            let frame = Frame {
                left,
                top,
                width: repo.width,
                height: repo.height,
            };
            for (place, node) in repo.nodes.iter().enumerate() {
                self.spots[*node] = repo.spot(place, frame);
            }
            self.repos.push((repo.repo.clone(), frame));
            left += repo.width + gap;
        }
    }

    fn put_closed(&mut self, closed: &[usize], has_names: bool) {
        let in_a_row = closed_in_a_row(self.width, has_names);
        for (place, node) in closed.iter().enumerate() {
            let (row, column) = (place / in_a_row, place % in_a_row);
            self.spots[*node] = Spot {
                x: self.width - EDGE - (column as f32 + 0.5) * CLOSED.0,
                y: self.names + row as f32 * (CLOSED.1 + 8.) + CLOSED.1 / 2.,
            };
        }
    }

    fn settle(
        &mut self,
        graph: &LearnerGraphResult,
        concepts: &[usize],
        within: Frame,
        known: &Known,
    ) {
        let links = links_of(&graph.links, concepts);
        for (place, node) in concepts.iter().enumerate() {
            let id = NodeId::of(&graph.nodes[*node]);
            let start = known.get(&id).copied();
            let start = start.unwrap_or_else(|| self.start_of(*node, place, &links, within));
            self.spots[*node] = inside(start, within);
        }
        let center = (
            f64::from(within.left + within.width / 2.),
            f64::from(within.top + within.height * 0.45),
        );
        let is_known = |node: &usize| known.contains_key(&NodeId::of(&graph.nodes[*node]));
        let rounds = if concepts.iter().all(is_known) {
            0
        } else {
            ROUNDS
        };
        for round in 0..rounds {
            let left = 1. - round as f64 / ROUNDS as f64;
            self.pull(concepts, &links, center, left);
            for node in concepts {
                self.spots[*node] = inside(self.spots[*node], within);
            }
        }
        self.push_apart(concepts, within);
    }

    fn push_apart(&mut self, concepts: &[usize], within: Frame) {
        for _ in 0..MOST_PUSHES {
            let mut has_moved = false;
            for (place, one) in concepts.iter().enumerate() {
                for other in &concepts[place + 1..] {
                    has_moved |= self.push(*one, *other, within);
                }
            }
            if !has_moved {
                return;
            }
        }
    }

    fn push(&mut self, one: usize, other: usize, within: Frame) -> bool {
        let (from, to) = (self.spots[one], self.spots[other]);
        let (across, down) = (to.x - from.x, to.y - from.y);
        let far = across.hypot(down);
        if far >= CLOSEST_CONCEPTS - 1. {
            return false;
        }
        let (across, down) = if far < 1. {
            (1., 0.5)
        } else {
            (across / far, down / far)
        };
        let by = (CLOSEST_CONCEPTS - far) / 2.;
        let moved = |spot: Spot, by: f32| Spot {
            x: spot.x + across * by,
            y: spot.y + down * by,
        };
        self.spots[one] = inside(moved(from, -by), within);
        self.spots[other] = inside(moved(to, by), within);
        true
    }

    fn start_of(&self, node: usize, place: usize, links: &[(usize, usize)], within: Frame) -> Spot {
        let ends = links.iter().filter(|(from, _)| *from == node);
        let ends: Vec<f32> = ends.map(|(_, to)| self.spots[*to].x).collect();
        let nudge = (place % 7) as f32 * 9. - 27.;
        let x = if ends.is_empty() {
            within.left + within.width * 0.5
        } else {
            ends.iter().sum::<f32>() / ends.len() as f32
        };
        Spot {
            x: x + nudge,
            y: within.top + within.height * (0.3 + (place % 5) as f32 * 0.12),
        }
    }

    fn pull(
        &mut self,
        concepts: &[usize],
        links: &[(usize, usize)],
        center: (f64, f64),
        alpha: f64,
    ) {
        let mut is_free = vec![false; self.spots.len()];
        for node in concepts {
            is_free[*node] = true;
        }
        let nodes = self.spots.iter().zip(&is_free).map(|(spot, is_free)| {
            let (x, y) = (f64::from(spot.x), f64::from(spot.y));
            if *is_free {
                Node::default().position(x, y)
            } else {
                Node::default().fixed_position(x, y)
            }
        });
        let nodes: Vec<Node> = nodes.collect();
        let radius = move |node: usize| {
            if is_free[node] { AROUND_A_CONCEPT } else { 0. }
        };
        let mut simulation = SimulationBuilder::default()
            .with_alpha(alpha)
            .build(nodes)
            .add_force(
                "links",
                Link::new(links.to_vec()).distance(150.).strength(0.08),
            )
            .add_force("across", PositionX::new().x(center.0).strength(0.02))
            .add_force("down", PositionY::new().y(center.1).strength(0.06))
            .add_force("apart", Collide::new().radius(radius).iterations(4));
        simulation.tick(TICKS_IN_A_ROUND);
        let settled: Vec<[f64; 2]> = simulation.positions().collect();
        for node in concepts {
            let [x, y] = settled[*node];
            self.spots[*node] = Spot {
                x: x as f32,
                y: y as f32,
            };
        }
    }
}

fn links_of(links: &[GraphLink], concepts: &[usize]) -> Vec<(usize, usize)> {
    let ends = links
        .iter()
        .map(|link| (link.from as usize, link.to as usize));
    ends.filter(|(from, _)| concepts.contains(from)).collect()
}

fn inside(spot: Spot, within: Frame) -> Spot {
    let (across, up) = (CONCEPT.0 / 2., CONCEPT.1 / 2. - 6.);
    let left = within.left + across;
    let top = within.top + up;
    Spot {
        x: spot
            .x
            .clamp(left, (within.left + within.width - across).max(left)),
        y: spot
            .y
            .clamp(top, (within.top + within.height - up).max(top)),
    }
}

#[cfg(test)]
mod tests {
    use tako_protocol::learner::LinkIs;

    use super::*;

    const CANVAS: (f32, f32) = (760., 560.);

    fn repo(name: &str) -> RepoId {
        RepoId(format!("github.com/acme/{name}"))
    }

    fn code(name: &str, path: &str) -> GraphNode {
        GraphNode::Code {
            repo: repo(name),
            path: path.to_string(),
            level: 2,
        }
    }

    fn graph(repos: usize, areas: usize, concepts: usize) -> LearnerGraphResult {
        let mut graph = LearnerGraphResult::default();
        for own in 0..repos {
            let name = format!("repo-{own}");
            graph.open.push(repo(&name));
            let paths = (0..areas).map(|area| code(&name, &format!("src/{area}.ts")));
            graph.nodes.extend(paths);
        }
        let code = graph.nodes.len();
        for concept in 0..concepts {
            let from = graph.nodes.len();
            graph.nodes.push(GraphNode::Concept {
                name: format!("concept {concept}"),
                level: 3,
            });
            for to in [concept * 3, concept * 5 + 1] {
                graph.links.push(GraphLink {
                    from: from as u32,
                    to: (to % code.max(1)) as u32,
                    is: LinkIs::Tag,
                });
            }
        }
        graph
    }

    fn concept_spots(graph: &LearnerGraphResult, layout: &Layout) -> Vec<Spot> {
        let concepts = all(graph, |node| matches!(node, GraphNode::Concept { .. }));
        concepts.iter().map(|node| layout.spots[*node]).collect()
    }

    #[test]
    fn a_small_graph_fits_the_canvas() {
        let graph = graph(2, 4, 5);
        let layout = place(&graph, CANVAS, &Known::new());
        assert_eq!((layout.width, layout.height), CANVAS);
        assert_eq!(layout.repos.len(), 2);
        assert!(layout.repos.iter().all(|(_, frame)| frame.top == EDGE));
    }

    #[test]
    fn concepts_never_cover_each_other_or_a_repo() {
        for (repos, areas, concepts) in [(1, 36, 10), (2, 12, 20), (6, 12, 40)] {
            let graph = graph(repos, areas, concepts);
            let layout = place(&graph, CANVAS, &Known::new());
            let spots = concept_spots(&graph, &layout);
            for (index, one) in spots.iter().enumerate() {
                for other in &spots[index + 1..] {
                    let far = (one.x - other.x).hypot(one.y - other.y);
                    assert!(far > 62., "{repos} repos: {one:?} {other:?}");
                }
                for (_, frame) in &layout.repos {
                    let is_beside = one.y < frame.top || one.y > frame.top + frame.height;
                    assert!(is_beside, "{one:?} {frame:?}");
                }
                assert!(one.x > 0. && one.x < layout.width);
            }
        }
    }

    #[test]
    fn the_same_graph_always_looks_the_same() {
        let graph = graph(2, 6, 8);
        let first = place(&graph, CANVAS, &Known::new());
        assert_eq!(first, place(&graph, CANVAS, &Known::new()));
    }

    #[test]
    fn a_node_stays_close_to_where_it_was() {
        let graph = graph(2, 6, 8);
        let first = place(&graph, CANVAS, &Known::new());
        let ids = graph.nodes.iter().map(NodeId::of);
        let known: Known = ids.zip(first.spots.iter().copied()).collect();
        let again = place(&graph, CANVAS, &known);
        for (before, after) in first.spots.iter().zip(&again.spots) {
            let moved = (before.x - after.x).hypot(before.y - after.y);
            assert!(moved < 12., "{moved}");
        }
    }

    #[test]
    fn code_stays_in_the_box_of_its_repo() {
        let graph = graph(3, 12, 0);
        let layout = place(&graph, CANVAS, &Known::new());
        for (node, spot) in graph.nodes.iter().zip(&layout.spots) {
            let GraphNode::Code { repo, .. } = node else {
                continue;
            };
            let (_, frame) = layout.repos.iter().find(|(own, _)| own == repo).unwrap();
            assert!(spot.x > frame.left && spot.x < frame.left + frame.width);
            assert!(spot.y > frame.top && spot.y < frame.top + frame.height - 20.);
        }
    }
}
