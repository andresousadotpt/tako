use gpui::{
    AnyElement, Context, Div, InteractiveElement, IntoElement, KeyDownEvent, ParentElement, Render,
    StatefulInteractiveElement, Styled, Window, div, px,
};

use super::trouble::Cant;
use super::{BrainMap, Part, View};
use crate::main_area::empty_state;
use crate::pages::Page;
use crate::sidebar;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const PADDING: f32 = 32.;
const WIDE: f32 = 860.;
const CARD: f32 = 328.;
const BESIDE_THE_CARD: f32 = 28.;
const UNDER_THE_HEAD: f32 = 16.;
const UNDER_THE_LEGEND: f32 = 10.;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Room {
    pub map: f32,
    pub is_wide: bool,
}

impl Room {
    fn of(width: f32) -> Room {
        let is_wide = width >= WIDE;
        let card = if is_wide { CARD + BESIDE_THE_CARD } else { 0. };
        Room {
            map: width - card,
            is_wide,
        }
    }
}

impl Render for BrainMap {
    fn render(&mut self, window: &mut Window, cx: &mut Context<BrainMap>) -> impl IntoElement {
        let width = f32::from(window.viewport_size().width) - sidebar::WIDTH - 2. * PADDING;
        let page = div()
            .id("brain-map-page")
            .debug_selector(|| "brain-map-page".to_string())
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .track_focus(&self.focus)
            .capture_any_mouse_down(
                cx.listener(|page, _, window, cx| page.take_the_keys(window, cx)),
            )
            .capture_key_down(cx.listener(|page, pressed: &KeyDownEvent, window, cx| {
                let is_escape = pressed.keystroke.key == "escape" && page.menu.is_none();
                if is_escape && page.step_back(window, cx) {
                    cx.stop_propagation();
                }
            }))
            .on_key_down(cx.listener(|page, pressed: &KeyDownEvent, _, cx| {
                if pressed.keystroke.key == "escape" {
                    page.pick_nothing(cx);
                }
            }));
        let has_no_repo = self.repos.read().is_some_and(Vec::is_empty);
        if let Some(empty) = Page::BrainMap.empty_state().filter(|_| has_no_repo) {
            return page.child(empty_state(&empty, cx));
        }
        self.say_what_the_filter_searches(window, cx);
        let room = Room::of(width);
        self.make_room_for_the_graph(room, f32::from(window.viewport_size().height), cx);
        let under_the_head = match self.view {
            View::Graph if room.is_wide => UNDER_THE_LEGEND,
            View::Graph | View::RepoMap => UNDER_THE_HEAD,
        };
        page.pt(px(28.))
            .px(px(PADDING))
            .pb(px(PADDING))
            .child(self.head(room, cx).w(px(room.map)))
            .child(
                div()
                    .flex()
                    .flex_none()
                    .mt(px(under_the_head))
                    .child(self.body(room, cx)),
            )
    }
}

impl BrainMap {
    fn body(&self, room: Room, cx: &Context<BrainMap>) -> AnyElement {
        if let Part::Failed(why) = &self.repos {
            let trouble = self.trouble(Cant::Draw, why, cx);
            return trouble.w(px(room.map)).into_any_element();
        }
        match self.view {
            View::Graph => self.graph(room, cx).into_any_element(),
            View::RepoMap => self.repo_map(room, cx).into_any_element(),
        }
    }
}

pub(super) fn beside_the_card(map: Div, card: Option<Div>, room: Room) -> Div {
    let map = map.flex().flex_col().flex_none().w(px(room.map));
    if room.is_wide {
        let card = card.map(|card| card.flex_none().w(px(CARD)));
        div()
            .flex()
            .items_start()
            .gap(px(BESIDE_THE_CARD))
            .child(map)
            .children(card)
    } else {
        div().child(map.children(card.map(|card| card.mt(px(16.)))))
    }
}

pub(super) fn sentence(text: impl Into<gpui::SharedString>, cx: &gpui::App) -> Div {
    div().text_role(TextRole::Body, cx).child(text.into())
}

pub(super) fn card_box(id: &'static str, cx: &gpui::App) -> Div {
    let palette = cx.palette();
    div()
        .debug_selector(move || id.to_string())
        .flex()
        .flex_col()
        .px(px(18.))
        .py(px(16.))
        .rounded(px(10.))
        .border_1()
        .border_color(hsla(palette.border))
        .bg(hsla(palette.background))
        .text_color(hsla(palette.text))
}
