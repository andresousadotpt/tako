mod drawing;
mod layout;

use std::path::PathBuf;

use gpui::{
    AnyElement, App, Bounds, Context, Div, EventEmitter, InteractiveElement, IntoElement,
    KeyBinding, ParentElement, Pixels, Stateful, StatefulInteractiveElement, Styled, actions, div,
    px,
};
use gpui_component::ElementExt;
use tako_app::live_sessions::LiveSession;
use tako_protocol::task::{RunStageArm, Task};
use tako_protocol::trace::{Trace, TraceNow};
use tako_terminal::visible;

use self::layout::{BOX_HEIGHT, CARD_HEIGHT, CARD_WIDTH, Layout, MARK, Spot};
use super::{Place, SidePane, Tab};
use crate::editor::view::OpenInEditor;
use crate::labels::trace as labels;
use crate::learning_session::step_card::what_it_read;
use crate::parts::button::{ButtonKind, NamedButton, button, is_a_stop_for_tab};
use crate::parts::raised::raised;
use crate::parts::repo_badge::{BadgeSize, name_of_repo, repo_badge};
use crate::parts::tabs::tab;
use crate::text_width::letter_width;
use crate::theme::palette::Color;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const KEY_CONTEXT: &str = "TraceMap";
const PADDING: f32 = 12.;
const IN_A_BOX: f32 = 12.;
const ROW: f32 = 36.;
const SQUARE: f32 = 11.;
const READER: &str = "Reader";

actions!(trace_map, [CloseTheFile]);

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([KeyBinding::new("escape", CloseTheFile, Some(KEY_CONTEXT))]);
}

pub struct ItsHere(pub usize);

impl EventEmitter<ItsHere> for SidePane {}

#[derive(Default)]
pub struct MapTab {
    was_shown: bool,
    picked: Option<Picked>,
    room: Option<Pixels>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Picked {
    file: usize,
    path: Option<PathBuf>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Known {
    Traced,
    Before,
    Fog,
}

impl Known {
    fn of(file: usize, trace: &Trace) -> Known {
        if trace.hops.iter().any(|hop| hop.file == file) {
            Known::Traced
        } else if trace.files[file].you_knew_it {
            Known::Before
        } else {
            Known::Fog
        }
    }

    fn colors(self, cx: &App) -> (Color, Color) {
        let palette = cx.palette();
        match self {
            Known::Traced => (palette.tako_blue, palette.on_tako_blue),
            Known::Before => (palette.known[0], palette.on_known[0]),
            Known::Fog => (palette.border, palette.muted),
        }
    }

    fn in_words(self) -> &'static str {
        match self {
            Known::Traced => labels::YOU_TRACED_IT,
            Known::Before => labels::YOU_KNEW_IT,
            Known::Fog => labels::STILL_IN_FOG,
        }
    }
}

impl SidePane {
    fn task_with_a_map<'a>(&self, cx: &'a App) -> Option<(&'a Task, &'a Trace)> {
        let task = self.info(cx)?.task.as_ref()?;
        Some((task, task.trace()?))
    }

    pub(super) fn follow_the_map(&mut self, cx: &App) {
        let has_a_map = self.task_with_a_map(cx).is_some();
        if has_a_map && !self.map.was_shown && self.tab == Tab::Story {
            self.tab = Tab::Map;
        } else if !has_a_map && self.tab == Tab::Map {
            self.tab = Tab::default();
        }
        if !has_a_map {
            self.map.picked = None;
        }
        self.map.was_shown = has_a_map;
    }

    pub(super) fn map_tab(
        &self,
        open_tab: Option<Tab>,
        cx: &Context<SidePane>,
    ) -> Option<Stateful<Div>> {
        self.task_with_a_map(cx)?;
        let is_open = open_tab == Some(Tab::Map);
        let tab = tab("map-tab", labels::MAP, None, is_open, cx);
        Some(tab.on_click(cx.listener(|pane, _, _, cx| pane.pick(Tab::Map, cx))))
    }

    pub(super) fn the_map(&self, cx: &Context<SidePane>) -> AnyElement {
        let Some((task, trace)) = self.task_with_a_map(cx) else {
            return div().into_any_element();
        };
        let is_a_list = self.place == Place::InOneColumn;
        let map = if is_a_list {
            self.as_a_list(trace, cx).into_any_element()
        } else {
            self.as_a_picture(trace, cx)
        };
        let content = div()
            .flex()
            .flex_col()
            .flex_none()
            .child(self.about_the_map(task, trace, cx))
            .child(map)
            .child(legend(cx));
        div()
            .id("the-map")
            .debug_selector(|| "the-map".to_string())
            .key_context(KEY_CONTEXT)
            .on_action(cx.listener(|pane, _: &CloseTheFile, _, cx| {
                if !pane.closes_the_file(cx) {
                    cx.propagate();
                }
            }))
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .p(px(PADDING))
            .overflow_y_scroll()
            .child(self.measured(content, cx))
            .into_any_element()
    }

    fn measured(&self, content: Div, cx: &Context<SidePane>) -> impl IntoElement + use<> {
        let known = self.map.room;
        let this = cx.weak_entity();
        content.on_prepaint(move |bounds: Bounds<Pixels>, window, cx| {
            let room = Some(bounds.size.width);
            if known != room {
                window.defer(cx, move |_, cx| {
                    this.update(cx, |this, cx| {
                        this.map.room = room;
                        cx.notify();
                    })
                    .ok();
                });
            }
        })
    }

    fn about_the_map(&self, task: &Task, trace: &Trace, cx: &App) -> Div {
        let reader = who_made_it(task);
        let live = self.live(cx);
        let read = reader
            .zip(live)
            .map_or(0, |(arm, live)| files_read(live, arm));
        let name = reader.map_or(READER, |arm| arm.name.as_str());
        let palette = cx.palette();
        div()
            .child(
                div()
                    .text_role(TextRole::Heading, cx)
                    .text_color(hsla(palette.text))
                    .child(labels::map_of(name)),
            )
            .child(
                div()
                    .mt(px(3.))
                    .mb(px(9.))
                    .text_role(TextRole::Detail, cx)
                    .text_color(hsla(palette.muted))
                    .child(labels::these_matter(read, trace.files.len())),
            )
    }

    fn as_a_picture(&self, trace: &Trace, cx: &Context<SidePane>) -> AnyElement {
        let Some(room) = self.map.room else {
            return div().into_any_element();
        };
        let layout = Layout::of(&trace.files, f32::from(room));
        let is_asked = trace.asks() && self.map.picked.is_none();
        let last_hop = trace.hops.last().filter(|_| is_asked);
        let mark = last_hop.map(|hop| hop.file);
        let mark = mark
            .and_then(|file| layout.boxes.get(file))
            .map(|own| own.mark());
        let columns = layout.columns.iter().map(|column| {
            div()
                .absolute()
                .left(px(column.left))
                .top(px(12.))
                .w(px(column.width))
                .h(px(layout.height - 24.))
                .rounded(px(10.))
                .border_1()
                .border_color(hsla(cx.palette().border))
                .bg(hsla(cx.palette().raised))
                .flex()
                .gap(px(6.))
                .px(px(11.))
                .pt(px(10.))
                .child(repo_badge(&column.repo.0, BadgeSize::Medium, cx))
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_role(TextRole::Button, cx)
                        .text_color(hsla(cx.palette().text))
                        .child(name_of_repo(&column.repo, cx)),
                )
        });
        let boxes = layout.boxes.iter().enumerate().map(|(file, own)| {
            let at = Spot {
                x: own.left,
                y: own.top,
            };
            self.file_box(file, at, own.width, trace, cx)
        });
        let card = self.map.picked.as_ref().and_then(|picked| {
            let spot = layout.card(picked.file)?;
            let card = self.file_card(picked, trace, cx)?;
            Some(card.absolute().left(px(spot.x)).top(px(spot.y)))
        });
        let map = div()
            .relative()
            .flex_none()
            .w(px(layout.width))
            .h(px(layout.height))
            .rounded(px(10.))
            .bg(hsla(cx.palette().sidebar))
            .children(columns)
            .child(drawing::lines(&layout.lines(trace), mark, cx))
            .children(boxes)
            .children(mark.map(|spot| next_mark(spot, cx)))
            .children(card);
        div()
            .id("map-scroll")
            .debug_selector(|| "map-picture".to_string())
            .overflow_x_scroll()
            .child(map)
            .into_any_element()
    }

    fn file_box(
        &self,
        file: usize,
        at: Spot,
        width: f32,
        trace: &Trace,
        cx: &Context<SidePane>,
    ) -> Stateful<Div> {
        let palette = cx.palette();
        let known = Known::of(file, trace);
        let (fill, ink) = known.colors(cx);
        let is_picked = self.map.picked.as_ref().is_some_and(|own| own.file == file);
        let (fill, ink) = if is_picked {
            (palette.raised, palette.text)
        } else {
            (fill, ink)
        };
        let edge = if is_picked {
            palette.active
        } else if was_tried(file, trace) {
            palette.soon
        } else {
            fill
        };
        let letter = f32::from(letter_width(px(TextRole::MonoSmall.style().size), cx));
        let most = ((width - 2. * IN_A_BOX) / letter).floor() as usize;
        let path = visible(&trace.files[file].path);
        let element = self.pickable(file, trace, cx);
        element
            .absolute()
            .left(px(at.x))
            .top(px(at.y))
            .w(px(width))
            .h(px(BOX_HEIGHT))
            .flex()
            .items_center()
            .px(px(IN_A_BOX - 2.))
            .rounded(px(7.))
            .border_2()
            .border_color(hsla(edge))
            .bg(hsla(fill))
            .text_role(TextRole::MonoSmall, cx)
            .text_color(hsla(ink))
            .whitespace_nowrap()
            .overflow_hidden()
            .child(the_end_of(&path, most))
    }

    fn pickable(&self, file: usize, trace: &Trace, cx: &Context<SidePane>) -> Stateful<Div> {
        let path = visible(&trace.files[file].path);
        let active = hsla(cx.palette().active);
        let known = Known::of(file, trace);
        let name = format!("{path}. {}", known.in_words());
        let element = div()
            .id(("map-file", file))
            .button_named(name)
            .debug_selector(move || format!("map-file-{file}-{known:?}"));
        is_a_stop_for_tab(element)
            .cursor_pointer()
            .focus_visible(move |style| style.border_color(active))
            .on_click(cx.listener(move |pane, _, _, cx| {
                cx.stop_propagation();
                pane.picks_the_file(file, cx);
            }))
    }

    fn picks_the_file(&mut self, file: usize, cx: &mut Context<SidePane>) {
        if self.map.picked.as_ref().is_some_and(|own| own.file == file) {
            self.closes_the_file(cx);
            return;
        }
        let path = self.task_with_a_map(cx).and_then(|(_, trace)| {
            let own = trace.files.get(file)?;
            self.info(cx)?.path_of_a_change(&own.repo, &own.path)
        });
        self.map.picked = Some(Picked {
            file,
            path: path.filter(|path| path.exists()),
        });
        cx.notify();
    }

    #[cfg(test)]
    pub fn shows_the_card_of(&mut self, file: usize, cx: &mut Context<SidePane>) {
        let path = Some(PathBuf::from("/w/file.ts"));
        self.map.picked = Some(Picked { file, path });
        cx.notify();
    }

    pub fn closes_the_file(&mut self, cx: &mut Context<SidePane>) -> bool {
        let was_open = self.map.picked.take().is_some();
        cx.notify();
        was_open
    }

    fn file_card(
        &self,
        picked: &Picked,
        trace: &Trace,
        cx: &Context<SidePane>,
    ) -> Option<Stateful<Div>> {
        let file = trace.files.get(picked.file)?;
        let palette = cx.palette();
        let about = match &picked.path {
            Some(_) => labels::lines(file.lines),
            None => labels::IT_IS_GONE.to_string(),
        };
        let head = div()
            .flex()
            .items_center()
            .gap(px(6.))
            .child(repo_badge(&file.repo.0, BadgeSize::Medium, cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_role(TextRole::Mono, cx)
                    .text_color(hsla(palette.text))
                    .child(visible(&file.path)),
            )
            .child(
                div()
                    .flex_none()
                    .text_role(TextRole::Small, cx)
                    .text_color(hsla(palette.muted))
                    .child(about),
            );
        let number = picked.file;
        let its_here = trace.asks().then(|| {
            button("its-here", labels::ITS_HERE, ButtonKind::Primary, cx)
                .debug_selector(|| "its-here".to_string())
                .on_click(cx.listener(move |pane, _, _, cx| {
                    pane.closes_the_file(cx);
                    cx.emit(ItsHere(number));
                }))
        });
        let read_it = picked.path.clone().map(|path| {
            button("read-it", labels::READ_IT, ButtonKind::Secondary, cx)
                .debug_selector(|| "read-it".to_string())
                .on_click(cx.listener(move |_, _, _, cx| {
                    cx.emit(OpenInEditor::at_line(path.clone(), 1));
                }))
        });
        let card = raised(10., cx)
            .id("map-file-card")
            .debug_selector(|| "map-file-card".to_string())
            .occlude()
            .flex_col()
            .justify_between()
            .w(px(CARD_WIDTH))
            .h(px(CARD_HEIGHT))
            .px(px(13.))
            .py(px(12.))
            .child(head)
            .child(
                div()
                    .flex()
                    .gap(px(8.))
                    .children(its_here)
                    .children(read_it),
            )
            .on_mouse_down_out(cx.listener(|pane, _, _, cx| {
                pane.closes_the_file(cx);
            }));
        Some(card)
    }

    fn as_a_list(&self, trace: &Trace, cx: &Context<SidePane>) -> Div {
        let palette = cx.palette();
        let rows = trace.files.iter().enumerate().map(|(file, own)| {
            let (fill, _) = Known::of(file, trace).colors(cx);
            let square = div().flex_none().size(px(SQUARE)).rounded(px(3.));
            let square = if was_tried(file, trace) {
                square.border_1().border_color(hsla(palette.soon))
            } else {
                square
            };
            let row = self
                .pickable(file, trace, cx)
                .flex()
                .items_center()
                .gap(px(10.))
                .h(px(ROW))
                .px(px(15.))
                .child(square.bg(hsla(fill)))
                .child(repo_badge(&own.repo.0, BadgeSize::Medium, cx))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_role(TextRole::Mono, cx)
                        .text_color(hsla(palette.text))
                        .child(visible(&own.path)),
                );
            let under_another = div().border_t_1().border_color(hsla(palette.border));
            if file == 0 { div() } else { under_another }.child(row)
        });
        let card = self.map.picked.as_ref().and_then(|picked| {
            let card = self.file_card(picked, trace, cx)?;
            let top = (picked.file + 1) as f32 * (ROW + 1.) + 4.;
            Some(card.absolute().left(px(PADDING)).top(px(top)))
        });
        div()
            .relative()
            .debug_selector(|| "map-list".to_string())
            .rounded(px(9.))
            .border_1()
            .border_color(hsla(palette.border))
            .bg(hsla(palette.raised))
            .children(rows)
            .children(card)
    }

    fn live<'a>(&self, cx: &'a App) -> Option<&'a LiveSession> {
        let session = self.story.read(cx).session()?;
        self.connection.read(cx).live_sessions().session(session)
    }
}

fn who_made_it(task: &Task) -> Option<&RunStageArm> {
    let run = task.run.as_ref()?;
    run.stages.iter().flat_map(|stage| &stage.arms).next()
}

fn files_read(live: &LiveSession, arm: &RunStageArm) -> usize {
    what_it_read(live, &arm.arm).0
}

fn was_tried(file: usize, trace: &Trace) -> bool {
    matches!(trace.now, TraceNow::Asks { not_in: Some(tried), .. } if tried == file)
}

fn the_end_of(path: &str, most: usize) -> String {
    let letters = path.chars().count();
    if letters <= most {
        return path.to_string();
    }
    let kept = most.saturating_sub(1);
    let end: String = path.chars().skip(letters - kept).collect();
    format!("…{end}")
}

fn next_mark(spot: Spot, cx: &App) -> Div {
    let palette = cx.palette();
    div()
        .debug_selector(|| "next-hop-mark".to_string())
        .absolute()
        .left(px(spot.x))
        .top(px(spot.y))
        .size(px(MARK))
        .flex()
        .items_center()
        .justify_center()
        .rounded_full()
        .border_1()
        .border_color(hsla(palette.active))
        .bg(hsla(palette.ice))
        .text_role(TextRole::Button, cx)
        .text_color(hsla(palette.tako_blue_text))
        .child("?")
}

fn legend(cx: &App) -> Div {
    let kinds = [Known::Traced, Known::Before, Known::Fog];
    div()
        .mt(px(12.))
        .flex()
        .flex_wrap()
        .gap_x(px(22.))
        .gap_y(px(6.))
        .children(kinds.map(|known| {
            let (fill, _) = known.colors(cx);
            div()
                .flex()
                .items_center()
                .gap(px(7.))
                .child(div().size(px(SQUARE)).rounded(px(3.)).bg(hsla(fill)))
                .child(
                    div()
                        .text_role(TextRole::Detail, cx)
                        .text_color(hsla(cx.palette().muted))
                        .child(known.in_words()),
                )
        }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_path_keeps_its_end() {
        assert_eq!(the_end_of("sync/client.ts", 20), "sync/client.ts");
        assert_eq!(
            the_end_of("src/server/routes/sync.ts", 15),
            "…routes/sync.ts"
        );
    }
}
