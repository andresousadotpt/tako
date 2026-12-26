use std::rc::Rc;

use gpui::prelude::FluentBuilder;
use gpui::{
    App, Context, Div, FocusHandle, Hsla, InteractiveElement, IntoElement, KeyBinding,
    ParentElement, RenderOnce, Role, SharedString, Stateful, StatefulInteractiveElement, Styled,
    Toggled, Window, actions, div, px, transparent_black,
};

use crate::parts::button::is_a_stop_for_tab;
use crate::parts::radio_list::OnPick;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

actions!(picture_cards, [PreviousPicture, NextPicture]);

const KEY_CONTEXT: &str = "PictureCards";
pub const PICTURE_WIDTH: f32 = 168.;
pub const PICTURE_HEIGHT: f32 = 72.;
pub const OUTLINE: f32 = 4.;
const OUTLINE_LINE: f32 = 2.;
const GAP: f32 = 14.;
const LABEL_GAP: f32 = 5.;
const OFF: f32 = 0.45;

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("left", PreviousPicture, Some(KEY_CONTEXT)),
        KeyBinding::new("right", NextPicture, Some(KEY_CONTEXT)),
    ]);
}

pub struct PictureCard {
    pub label: SharedString,
    pub picture: Div,
    pub is_picked: bool,
}

#[derive(IntoElement)]
pub struct PictureCards {
    id: &'static str,
    name: SharedString,
    cards: Vec<PictureCard>,
    on_pick: Option<OnPick>,
}

struct Focus(Vec<FocusHandle>);

impl PictureCards {
    pub fn new(
        id: &'static str,
        name: impl Into<SharedString>,
        cards: Vec<PictureCard>,
    ) -> PictureCards {
        PictureCards {
            id,
            name: name.into(),
            cards,
            on_pick: None,
        }
    }

    pub fn on_pick(
        mut self,
        on_pick: impl Fn(usize, &mut Window, &mut App) + 'static,
    ) -> PictureCards {
        self.on_pick = Some(Rc::new(on_pick));
        self
    }

    fn focus_handles(&self, window: &mut Window, cx: &mut App) -> Rc<[FocusHandle]> {
        let count = self.cards.len();
        let focus = window.use_keyed_state(self.id, cx, |_, _| Focus(Vec::new()));
        focus.update(cx, |focus, cx: &mut Context<Focus>| {
            focus.0.resize_with(count, || cx.focus_handle());
        });
        let focused = |handle: &FocusHandle| handle.is_focused(window);
        let handles = &focus.read(cx).0;
        let stop = handles
            .iter()
            .position(focused)
            .or_else(|| self.cards.iter().position(|card| card.is_picked))
            .unwrap_or_default();
        handles
            .iter()
            .enumerate()
            .map(|(place, handle)| handle.clone().tab_index(0).tab_stop(place == stop))
            .collect()
    }
}

fn move_focus(handles: &[FocusHandle], step: isize, window: &mut Window, cx: &mut App) {
    let Some(now) = handles.iter().position(|handle| handle.is_focused(window)) else {
        return;
    };
    let next = (now as isize + step).rem_euclid(handles.len() as isize) as usize;
    handles[next].focus(window, cx);
}

impl RenderOnce for PictureCards {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let handles = self.focus_handles(window, cx);
        let (previous, next) = (Rc::clone(&handles), Rc::clone(&handles));
        let (id, on_pick) = (self.id, self.on_pick);
        let cards = self.cards.into_iter().enumerate().map(|(place, card)| {
            let Some(on_pick) = on_pick.clone() else {
                return card_box(id, place, card, false, cx).opacity(OFF);
            };
            let is_focused = handles[place].is_focused(window) && window.last_input_was_keyboard();
            is_a_stop_for_tab(card_box(id, place, card, is_focused, cx))
                .track_focus(&handles[place])
                .cursor_pointer()
                .on_click(move |_, window, cx| on_pick(place, window, cx))
        });
        div()
            .id(id)
            .debug_selector(move || id.to_string())
            .role(Role::RadioGroup)
            .aria_label(self.name)
            .key_context(KEY_CONTEXT)
            .on_action(move |_: &PreviousPicture, window, cx| move_focus(&previous, -1, window, cx))
            .on_action(move |_: &NextPicture, window, cx| move_focus(&next, 1, window, cx))
            .flex()
            .flex_wrap()
            .min_w_0()
            .max_w_full()
            .gap_x(px(GAP - 2. * OUTLINE))
            .gap_y(px(GAP))
            .children(cards)
    }
}

fn outline(is_picked: bool, is_focused: bool, cx: &App) -> Hsla {
    let palette = cx.palette();
    match (is_picked, is_focused) {
        (true, false) => hsla(palette.tako_blue_text),
        (true, true) => hsla(palette.active),
        (false, true) => hsla(palette.faint),
        (false, false) => transparent_black(),
    }
}

fn card_box(
    id: &'static str,
    place: usize,
    card: PictureCard,
    is_focused: bool,
    cx: &App,
) -> Stateful<Div> {
    let palette = cx.palette();
    let PictureCard {
        label,
        picture,
        is_picked,
    } = card;
    let group = SharedString::from(format!("{id}-{place}"));
    let selector = format!("{id}-{label}");
    let (role, color) = if is_picked {
        (TextRole::Button, palette.text)
    } else {
        (TextRole::Detail, palette.muted)
    };
    let darker = hsla(palette.text);
    let edge = hsla(palette.border_strong);
    div()
        .id((id, place))
        .debug_selector(move || selector.clone())
        .role(Role::RadioButton)
        .aria_label(label.clone())
        .aria_toggled(if is_picked {
            Toggled::True
        } else {
            Toggled::False
        })
        .group(group.clone())
        .flex()
        .flex_col()
        .flex_none()
        .items_center()
        .gap(px(LABEL_GAP))
        .child(
            div()
                .debug_selector(move || {
                    let state = if is_picked { "picked" } else { "not-picked" };
                    format!("{id}-{place}-{state}")
                })
                .rounded(px(11.))
                .border_2()
                .border_color(outline(is_picked, is_focused, cx))
                .p(px(OUTLINE - OUTLINE_LINE))
                .child(
                    picture
                        .when(is_focused, |picture| {
                            picture.debug_selector(move || format!("{id}-{place}-focused"))
                        })
                        .relative()
                        .flex_none()
                        .w(px(PICTURE_WIDTH))
                        .h(px(PICTURE_HEIGHT))
                        .overflow_hidden()
                        .rounded(px(8.))
                        .border_1()
                        .border_color(hsla(palette.border))
                        .group_hover(group.clone(), move |style| style.border_color(edge)),
                ),
        )
        .child(
            div()
                .w(px(PICTURE_WIDTH))
                .truncate()
                .text_center()
                .text_role(role, cx)
                .text_color(hsla(color))
                .group_hover(group, move |style| style.text_color(darker))
                .child(label),
        )
}
