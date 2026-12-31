use gpui::{
    App, Context, Div, InteractiveElement, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent,
    ParentElement, PinchEvent, Pixels, Point, ScrollEvent, StatefulInteractiveElement, Styled,
    canvas, div, px,
};
use tako_terminal::visible;

use super::super::trouble::Cant;
use super::super::view::{Room, beside_the_card, sentence};
use super::super::{BrainMap, Part, View};
use super::Drawn;
use super::drawing::Lens;
use super::replay::STRIP;
use crate::labels::brain_map as labels;
use crate::parts::button::{ButtonKind, button};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const AROUND_THE_CANVAS: f32 = 168.;
const AROUND_THE_CANVAS_WHEN_NARROW: f32 = 142.;
const LOWEST: f32 = 360.;
const AROUND_THE_TOOLS: f32 = 56.;
const A_LINE: f32 = 20.;
const BESIDE_A_REPO: f32 = 30.;
const NO_CONCEPTS: f32 = 270.;

impl BrainMap {
    pub(in super::super) fn make_room_for_the_graph(
        &mut self,
        room: Room,
        window_height: f32,
        cx: &mut Context<BrainMap>,
    ) {
        if self.view != View::Graph {
            return;
        }
        let around = if room.is_wide {
            AROUND_THE_CANVAS
        } else {
            AROUND_THE_CANVAS_WHEN_NARROW
        };
        self.fit_into((room.map, (window_height - around).max(LOWEST)), cx);
    }

    pub(in super::super) fn graph(&self, room: Room, cx: &Context<BrainMap>) -> Div {
        let drawn = match &self.graph.drawn {
            Part::NotRead => return div(),
            Part::Failed(why) => return self.trouble(Cant::Draw, why, cx).w(px(room.map)),
            Part::Read(drawn) => drawn,
        };
        let typed = self.graph.typed(cx);
        if drawn.graph.nodes.is_empty() && !typed.is_empty() {
            return nothing_fits(&typed, cx);
        }
        let column = div()
            .child(self.canvas(drawn, room, cx))
            .children(self.replay_strip(cx));
        let card = self.area_card(cx);
        let card = card.or_else(|| self.concept_card(cx).filter(|_| room.is_wide));
        beside_the_card(column, card, room)
    }

    fn canvas(&self, drawn: &Drawn, room: Room, cx: &Context<BrainMap>) -> Div {
        let palette = cx.palette();
        let (_, height) = self.shown_canvas();
        let small_card = self.small_concept_card(cx).filter(|_| !room.is_wide);
        let toolbar = small_card.is_none().then(|| self.toolbar(cx));
        let corner = self.graph.corner.clone();
        let find_the_corner = canvas(
            move |bounds, _, _| corner.set(bounds.origin),
            |_, (), _, _| {},
        )
        .absolute()
        .size_full();
        div()
            .debug_selector(|| "graph".to_string())
            .relative()
            .flex_none()
            .w_full()
            .h(px(height))
            .rounded(px(10.))
            .border_1()
            .border_color(hsla(palette.border))
            .bg(hsla(palette.subtle))
            .overflow_hidden()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|page, pressed: &MouseDownEvent, _, _| {
                    page.start_a_drag(pressed.position);
                }),
            )
            .on_mouse_move(cx.listener(|page, moved: &MouseMoveEvent, _, cx| {
                if moved.pressed_button == Some(MouseButton::Left) {
                    page.drag_to(moved.position, cx);
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|page, _, _, cx| page.end_the_drag(cx)),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|page, _, _, _| page.drop_the_drag()),
            )
            .on_scroll(cx.listener(|page, scrolled: &ScrollEvent, _, cx| {
                let by = scrolled.delta.pixel_delta(px(A_LINE));
                if scrolled.modifiers == Modifiers::command() {
                    let closer = (f32::from(by.y) / 200.).exp();
                    page.zoom_around(closer, page.on_the_canvas(scrolled.position), cx);
                } else {
                    page.pan(by, cx);
                }
                cx.stop_propagation();
            }))
            .on_pinch(cx.listener(|page, pinched: &PinchEvent, _, cx| {
                let at = page.on_the_canvas(pinched.position);
                page.zoom_around(1. + pinched.delta, at, cx);
                cx.stop_propagation();
            }))
            .child(find_the_corner)
            .child(self.picture(drawn, cx))
            .children(self.no_concepts_yet(drawn, cx))
            .children(toolbar)
            .children(small_card)
    }

    pub(super) fn shown_canvas(&self) -> (f32, f32) {
        let (width, height) = self.graph.canvas;
        let strip = if self.graph.replay.is_some() {
            STRIP
        } else {
            0.
        };
        (width, height - strip)
    }

    pub(super) fn room_above_the_tools(&self) -> (f32, f32) {
        above_the_tools(self.shown_canvas())
    }

    fn on_the_canvas(&self, at: Point<Pixels>) -> (f32, f32) {
        let from_the_corner = at - self.graph.corner.get();
        (f32::from(from_the_corner.x), f32::from(from_the_corner.y))
    }

    fn no_concepts_yet(&self, drawn: &Drawn, cx: &Context<BrainMap>) -> Option<Div> {
        let is_whole = self.graph.typed(cx).is_empty();
        if drawn.graph.concepts > 0 || drawn.graph.nodes.is_empty() || !is_whole {
            return None;
        }
        let palette = cx.palette();
        let lens: Lens = self
            .graph
            .camera
            .lens(&drawn.layout, self.room_above_the_tools());
        let spot = lens.spot(drawn.layout.beside_the_repos(BESIDE_A_REPO, NO_CONCEPTS));
        Some(
            div()
                .debug_selector(|| "no-concepts-yet".to_string())
                .absolute()
                .left(px(spot.x))
                .top(px(spot.y))
                .w(px(NO_CONCEPTS))
                .flex()
                .flex_col()
                .items_start()
                .child(
                    div()
                        .text_role(TextRole::Heading, cx)
                        .text_color(hsla(palette.text))
                        .child(labels::NO_CONCEPTS_YET),
                )
                .child(
                    sentence(labels::HOW_CONCEPTS_COME, cx)
                        .mt(px(9.))
                        .text_color(hsla(palette.muted)),
                )
                .child(
                    button(
                        "open-the-repo-map",
                        labels::OPEN_THE_REPO_MAP,
                        ButtonKind::Secondary,
                        cx,
                    )
                    .debug_selector(|| "open-the-repo-map".to_string())
                    .mt(px(13.))
                    .on_click(cx.listener(|page, _, _, cx| page.show_the(View::RepoMap, cx))),
                ),
        )
    }
}

pub(super) fn over_the_graph(element: Div, cx: &Context<BrainMap>) -> Div {
    let take_the_keys =
        cx.listener(|page: &mut BrainMap, _, window, cx| page.take_the_keys(window, cx));
    element
        .occlude()
        .on_mouse_down(MouseButton::Left, take_the_keys)
}

pub(super) fn above_the_tools((width, height): (f32, f32)) -> (f32, f32) {
    (width, height - AROUND_THE_TOOLS)
}

fn nothing_fits(typed: &str, cx: &App) -> Div {
    let palette = cx.palette();
    div()
        .debug_selector(|| "nothing-fits".to_string())
        .flex()
        .flex_col()
        .gap(px(4.))
        .child(
            sentence(labels::nothing_in_the_graph_has(&visible(typed)), cx)
                .text_color(hsla(palette.text)),
        )
        .child(sentence(labels::ESC_SHOWS_ALL, cx).text_color(hsla(palette.muted)))
}
