use gpui::{
    App, Bounds, Context, Div, FontWeight, Hsla, InteractiveElement, IntoElement, ParentElement,
    PathBuilder, Pixels, Point, Stateful, StatefulInteractiveElement, Styled, Window, canvas, div,
    point, px,
};
use tako_protocol::learner::{GraphNode, LinkIs, WorkedOn};
use tako_protocol::storage::RepoId;
use tako_terminal::visible;

use super::super::BrainMap;
use super::super::repo_map::boxes::colored;
use super::Drawn;
use super::layout::{Frame, Layout, NodeId, Spot};
use crate::labels::brain_map as labels;
use crate::parts::button::{NamedButton, is_a_stop_for_tab};
use crate::parts::repo_badge::{BadgeSize, badge_hue, name_of_repo, repo_badge};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const LINK: f32 = 1.2;
const BRIDGE: f32 = 2.;
const DASHES: [f32; 2] = [5., 4.];
const FARTHEST: f32 = 0.25;
const CLOSEST: f32 = 3.;
const ONE_ZOOM: f32 = 1.25;
const AROUND_THE_PICKED: f32 = 5.;
const WIDEST_LABEL: f32 = 126.;
const CODE_LABEL: f32 = 13.;
const A_DRAG: f32 = 3.;

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(super) struct Camera {
    yours: Option<Lens>,
    drag: Option<Drag>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Lens {
    zoom: f32,
    left: f32,
    top: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Drag {
    from: Point<Pixels>,
    lens: Lens,
    has_moved: bool,
}

impl Lens {
    fn that_shows_all(layout: &Layout, canvas: (f32, f32)) -> Lens {
        let (width, height) = canvas;
        let zoom = (width / layout.width).min(height / layout.height).min(1.);
        Lens {
            zoom,
            left: (width - layout.width * zoom) / 2.,
            top: (height - layout.height * zoom) / 2.,
        }
    }

    fn zoomed(self, by: f32, around: (f32, f32)) -> Lens {
        let zoom = (self.zoom * by).clamp(FARTHEST, CLOSEST);
        let kept = zoom / self.zoom;
        Lens {
            zoom,
            left: around.0 - (around.0 - self.left) * kept,
            top: around.1 - (around.1 - self.top) * kept,
        }
    }

    pub fn spot(self, spot: Spot) -> Spot {
        Spot {
            x: self.left + spot.x * self.zoom,
            y: self.top + spot.y * self.zoom,
        }
    }

    fn framed(self, frame: &Frame) -> Div {
        let corner = self.spot(Spot {
            x: frame.left,
            y: frame.top,
        });
        div()
            .absolute()
            .left(px(corner.x))
            .top(px(corner.y))
            .w(px(frame.width * self.zoom))
            .h(px(frame.height * self.zoom))
    }
}

impl Camera {
    pub fn lens(&self, layout: &Layout, canvas: (f32, f32)) -> Lens {
        self.yours
            .unwrap_or_else(|| Lens::that_shows_all(layout, canvas))
    }
}

impl BrainMap {
    fn lens(&self) -> Option<Lens> {
        let drawn = self.graph.drawn.read()?;
        Some(
            self.graph
                .camera
                .lens(&drawn.layout, self.room_above_the_tools()),
        )
    }

    pub(super) fn zoom(&mut self, closer: bool, cx: &mut Context<BrainMap>) {
        let by = if closer { ONE_ZOOM } else { 1. / ONE_ZOOM };
        let (width, height) = self.shown_canvas();
        self.zoom_around(by, (width / 2., height / 2.), cx);
    }

    pub(super) fn zoom_around(&mut self, by: f32, at: (f32, f32), cx: &mut Context<BrainMap>) {
        self.graph.camera.yours = self.lens().map(|lens| lens.zoomed(by, at));
        cx.notify();
    }

    pub(super) fn show_all_of_it(&mut self, cx: &mut Context<BrainMap>) {
        self.graph.camera = Camera::default();
        cx.notify();
    }

    pub(super) fn pan(&mut self, by: Point<Pixels>, cx: &mut Context<BrainMap>) {
        self.graph.camera.yours = self.lens().map(|lens| Lens {
            left: lens.left + f32::from(by.x),
            top: lens.top + f32::from(by.y),
            ..lens
        });
        cx.notify();
    }

    pub(super) fn start_a_drag(&mut self, from: Point<Pixels>) {
        self.graph.camera.drag = self.lens().map(|lens| Drag {
            from,
            lens,
            has_moved: false,
        });
    }

    pub(super) fn drag_to(&mut self, to: Point<Pixels>, cx: &mut Context<BrainMap>) {
        let Some(drag) = &mut self.graph.camera.drag else {
            return;
        };
        let moved = to - drag.from;
        let (across, down) = (f32::from(moved.x), f32::from(moved.y));
        drag.has_moved |= across.hypot(down) > A_DRAG;
        if drag.has_moved {
            self.graph.camera.yours = Some(Lens {
                left: drag.lens.left + across,
                top: drag.lens.top + down,
                ..drag.lens
            });
            cx.notify();
        }
    }

    pub(super) fn end_the_drag(&mut self, cx: &mut Context<BrainMap>) {
        let was_a_click = |drag: Drag| !drag.has_moved;
        if self.graph.camera.drag.take().is_some_and(was_a_click) {
            self.pick_nothing(cx);
        }
    }

    pub(super) fn drop_the_drag(&mut self) {
        self.graph.camera.drag = None;
    }

    pub(super) fn picture(&self, drawn: &Drawn, cx: &Context<BrainMap>) -> Div {
        let lens = self
            .graph
            .camera
            .lens(&drawn.layout, self.room_above_the_tools());
        let repos = drawn.layout.repos.iter();
        let repos = repos.map(|(repo, frame)| repo_box(repo, lens.framed(frame), lens.zoom, cx));
        let nodes = drawn.graph.nodes.iter().enumerate();
        let nodes = nodes.map(|(index, node)| {
            let spot = lens.spot(drawn.layout.spots[index]);
            self.node(index, node, spot, lens.zoom, cx)
        });
        div()
            .absolute()
            .size_full()
            .children(repos)
            .child(self.lines(drawn, lens, cx))
            .children(nodes)
            .children(self.bridges(drawn, lens, cx))
            .children(names_of_the_rest(drawn, self.graph.worked_on, lens, cx))
    }

    fn lines(&self, drawn: &Drawn, lens: Lens, cx: &App) -> impl IntoElement + use<> {
        let palette = cx.palette();
        let quiet = hsla(palette.border_strong);
        let blue = hsla(palette.tako_blue_text);
        let links = drawn.graph.links.iter();
        let links = links.filter(|link| self.graph.has_imports || link.is != LinkIs::Import);
        let lines: Vec<Line> = links
            .filter_map(|link| {
                let from = drawn.layout.spots.get(link.from as usize)?;
                let to = drawn.layout.spots.get(link.to as usize)?;
                let is_a_bridge = self.graph.waiting_bridge(drawn, link).is_some();
                Some(Line {
                    from: lens.spot(*from),
                    to: lens.spot(*to),
                    is_a_bridge,
                    color: if is_a_bridge { blue } else { quiet },
                })
            })
            .collect();
        canvas(
            |_, _, _| {},
            move |bounds, (), window, _| {
                for line in &lines {
                    line.draw(bounds, window);
                }
            },
        )
        .absolute()
        .size_full()
    }

    fn node(
        &self,
        index: usize,
        node: &GraphNode,
        spot: Spot,
        zoom: f32,
        cx: &Context<BrainMap>,
    ) -> Stateful<Div> {
        let id = NodeId::of(node);
        match node {
            GraphNode::ClosedRepo {
                repo,
                known_percent,
                areas,
            } => {
                let says = labels::closed_repo(*known_percent, *areas);
                let card = closed_repo(repo, says, spot, zoom, cx);
                self.clickable(card, index, node, name_of_repo(repo, cx), cx)
            }
            GraphNode::Concept { name, level } => {
                let level = self.graph.level_of(&id, *level);
                let is_picked = self.graph.picked.as_ref();
                let is_picked = is_picked.is_some_and(|picked| picked.name == *name);
                let shape = Shape::concept(level);
                let label = div()
                    .text_role(TextRole::Button, cx)
                    .text_size(px(12. * zoom))
                    .line_height(px(15. * zoom))
                    .text_color(hsla(cx.palette().text))
                    .child(visible(name));
                let look = Look {
                    spot,
                    zoom,
                    level,
                    is_picked,
                    label_is: LabelIs::Below,
                };
                let shown = shape.drawn(look, label, cx);
                self.clickable(shown, index, node, visible(name), cx)
            }
            GraphNode::Code { repo, path, level } => {
                let level = self.graph.level_of(&id, *level);
                let is_picked = self.area.is_picked(repo, path);
                let label = div()
                    .text_role(TextRole::MonoSmall, cx)
                    .text_size(px(10. * zoom))
                    .line_height(px(CODE_LABEL * zoom))
                    .text_color(hsla(cx.palette().label))
                    .child(labels::end_of_a_path(&visible(path)));
                let look = Look {
                    spot,
                    zoom,
                    level,
                    is_picked,
                    label_is: self.side_of_the_label(index),
                };
                let shown = Shape::code(level).drawn(look, label, cx);
                self.clickable(shown, index, node, visible(path), cx)
            }
        }
    }

    fn side_of_the_label(&self, node: usize) -> LabelIs {
        let Some(drawn) = self.graph.drawn.read() else {
            return LabelIs::Below;
        };
        let spots = &drawn.layout.spots;
        let mut bridges = drawn.graph.links.iter().filter(|link| {
            link.to as usize == node && self.graph.waiting_bridge(drawn, link).is_some()
        });
        let comes_from_below = |from: u32| {
            spots
                .get(from as usize)
                .is_some_and(|from| from.y > spots[node].y)
        };
        if bridges.any(|link| comes_from_below(link.from)) {
            LabelIs::Above
        } else {
            LabelIs::Below
        }
    }

    fn clickable(
        &self,
        shown: Div,
        index: usize,
        node: &GraphNode,
        name: String,
        cx: &Context<BrainMap>,
    ) -> Stateful<Div> {
        let picked = node.clone();
        let selector = format!("node-{name}");
        let active = hsla(cx.palette().active);
        is_a_stop_for_tab(shown.id(("node", index)).button_named(name))
            .debug_selector(move || selector)
            .rounded(px(8.))
            .border_1()
            .border_color(gpui::transparent_black())
            .cursor_pointer()
            .focus_visible(move |style| style.border_color(active))
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(|_, _, _, cx| cx.stop_propagation()),
            )
            .on_click(cx.listener(move |page, _, _, cx| {
                cx.stop_propagation();
                page.pick_a_node(&picked, cx);
            }))
    }

    fn bridges(&self, drawn: &Drawn, lens: Lens, cx: &Context<BrainMap>) -> Vec<Stateful<Div>> {
        let palette = cx.palette();
        let links = drawn.graph.links.iter().enumerate();
        let bridges = links.filter_map(|(index, link)| {
            let bridge = self.graph.waiting_bridge(drawn, link)?;
            let from = lens.spot(*drawn.layout.spots.get(link.from as usize)?);
            let to = lens.spot(*drawn.layout.spots.get(link.to as usize)?);
            Some((index, bridge, (from.x + to.x) / 2., (from.y + to.y) / 2.))
        });
        let pills = bridges.map(|(index, bridge, x, y)| {
            let pill = div().id(("bridge", index)).button_named(labels::BRIDGE);
            is_a_stop_for_tab(pill)
                .debug_selector(|| "bridge".to_string())
                .absolute()
                .left(px(x - 34.))
                .top(px(y - 10.))
                .flex()
                .items_center()
                .justify_center()
                .w(px(68.))
                .h(px(21.))
                .rounded_full()
                .bg(hsla(palette.tako_blue))
                .text_role(TextRole::Section, cx)
                .text_color(hsla(palette.on_tako_blue))
                .cursor_pointer()
                .on_mouse_down(
                    gpui::MouseButton::Left,
                    cx.listener(|_, _, _, cx| cx.stop_propagation()),
                )
                .on_click(cx.listener(move |page, _, _, cx| {
                    cx.stop_propagation();
                    page.pick_a_concept(bridge.concept.clone(), cx);
                }))
                .child(labels::BRIDGE_WITH_ITS_MARK)
        });
        pills.collect()
    }
}

struct Line {
    from: Spot,
    to: Spot,
    is_a_bridge: bool,
    color: Hsla,
}

impl Line {
    fn draw(&self, bounds: Bounds<Pixels>, window: &mut Window) {
        let at = |spot: Spot| bounds.origin + point(px(spot.x), px(spot.y));
        let mut path = if self.is_a_bridge {
            PathBuilder::stroke(px(BRIDGE)).dash_array(&DASHES.map(px))
        } else {
            PathBuilder::stroke(px(LINK))
        };
        path.move_to(at(self.from));
        path.line_to(at(self.to));
        if let Ok(path) = path.build() {
            window.paint_path(path, self.color);
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LabelIs {
    Above,
    Below,
}

struct Look {
    spot: Spot,
    zoom: f32,
    level: u8,
    is_picked: bool,
    label_is: LabelIs,
}

struct Shape {
    side: f32,
    is_round: bool,
}

impl Shape {
    fn concept(level: u8) -> Shape {
        let side = match level {
            0..=2 => 32.,
            3 => 36.,
            _ => 48.,
        };
        Shape {
            side,
            is_round: true,
        }
    }

    fn code(level: u8) -> Shape {
        let side = match level {
            0..=3 => 22.,
            _ => 28.,
        };
        Shape {
            side,
            is_round: false,
        }
    }

    fn drawn(&self, look: Look, label: Div, cx: &App) -> Div {
        let Look {
            spot,
            zoom,
            level,
            is_picked,
            label_is,
        } = look;
        let side = self.side * zoom;
        let corners = if self.is_round { side } else { 5. * zoom };
        let ring = AROUND_THE_PICKED * zoom;
        let blue = hsla(cx.palette().tako_blue_text);
        let around = is_picked.then(|| {
            div()
                .debug_selector(|| "picked-node".to_string())
                .absolute()
                .left(px(-ring))
                .top(px(-ring))
                .size(px(side + 2. * ring))
                .rounded(px(corners + ring))
                .border_2()
                .border_color(blue)
        });
        let width = WIDEST_LABEL * zoom;
        let gap = if is_picked { 8. } else { 5. } * zoom;
        let node = div()
            .absolute()
            .left(px(spot.x - width / 2.))
            .w(px(width))
            .flex()
            .items_center()
            .gap(px(gap));
        let top = spot.y - side / 2.;
        let node = match label_is {
            LabelIs::Above => node
                .flex_col_reverse()
                .top(px(top - gap - CODE_LABEL * zoom)),
            LabelIs::Below => node.flex_col().top(px(top)),
        };
        node.child(
            colored(div(), level, cx)
                .relative()
                .flex_none()
                .size(px(side))
                .rounded(px(corners))
                .children(around),
        )
        .child(label.max_w_full().truncate())
    }
}

fn repo_box(repo: &RepoId, frame: Div, zoom: f32, cx: &App) -> Div {
    let palette = cx.palette();
    let colors = palette.badges[badge_hue(&repo.0, cx)];
    let selector = format!("open-{}", repo.0);
    frame
        .debug_selector(move || selector)
        .rounded(px(14. * zoom))
        .bg(hsla(palette.washed(colors)))
        .child(
            title_of(repo, zoom, cx)
                .absolute()
                .left(px(12. * zoom))
                .top(px(10. * zoom)),
        )
}

fn title_of(repo: &RepoId, zoom: f32, cx: &App) -> Div {
    let colors = cx.palette().badges[badge_hue(&repo.0, cx)];
    let badge = (zoom > 0.6).then(|| repo_badge(&repo.0, BadgeSize::Medium, cx));
    div()
        .flex()
        .items_center()
        .gap(px(6.))
        .text_role(TextRole::Label, cx)
        .font_weight(FontWeight::SEMIBOLD)
        .text_size(px(13. * zoom))
        .line_height(px(16. * zoom))
        .text_color(hsla(colors.text))
        .children(badge)
        .child(name_of_repo(repo, cx))
}

fn closed_repo(repo: &RepoId, says: String, spot: Spot, zoom: f32, cx: &App) -> Div {
    let palette = cx.palette();
    let colors = palette.badges[badge_hue(&repo.0, cx)];
    let (width, height) = (196. * zoom, 54. * zoom);
    div()
        .absolute()
        .left(px(spot.x - width / 2.))
        .top(px(spot.y - height / 2.))
        .w(px(width))
        .h(px(height))
        .flex()
        .flex_col()
        .justify_center()
        .gap(px(5. * zoom))
        .px(px(12. * zoom))
        .bg(hsla(palette.washed(colors)))
        .child(title_of(repo, zoom, cx))
        .child(
            div()
                .text_role(TextRole::Small, cx)
                .text_size(px(11.5 * zoom))
                .line_height(px(14. * zoom))
                .text_color(hsla(colors.text))
                .truncate()
                .child(says),
        )
}

fn names_of_the_rest(drawn: &Drawn, worked_on: WorkedOn, lens: Lens, cx: &App) -> Option<Div> {
    let graph = &drawn.graph;
    let palette = cx.palette();
    let names = graph.other_repos.iter().map(|repo| name_of_repo(repo, cx));
    let names: Vec<String> = names.collect();
    let more = labels::repos_not_drawn(graph.more_repos, worked_on);
    if names.is_empty() && more.is_none() {
        return None;
    }
    let corner = lens.spot(Spot {
        x: 24.,
        y: drawn.layout.names,
    });
    Some(
        div()
            .debug_selector(|| "other-repos".to_string())
            .absolute()
            .left(px(corner.x))
            .top(px(corner.y))
            .flex()
            .flex_col()
            .gap(px(5. * lens.zoom))
            .text_role(TextRole::Detail, cx)
            .text_size(px(12. * lens.zoom))
            .line_height(px(15. * lens.zoom))
            .text_color(hsla(palette.muted))
            .child(names.join("   "))
            .children(more),
    )
}
