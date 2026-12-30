use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, AvailableSpace, Bounds, Context, Div, InteractiveElement, IntoElement,
    ParentElement, Pixels, SharedString, Stateful, StatefulInteractiveElement, Styled, Window,
    canvas, div, point, px, size,
};
use gpui_component::{Icon, Sizable};
use gpui_kit_assets::IconName;
use tako_app::terminal::ListedTerminal;
use tako_protocol::terminal::TerminalExit;

use super::fit::{GAP, places_that_fit};
use super::menu::MenuKind;
use super::places::{Place, place_of};
use super::{ItemKey, TerminalTab};
use crate::labels;
use crate::parts::button::NamedButton;
use crate::parts::repo_badge::{BadgeSize, badge_unless_scratch};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const HEIGHT: f32 = 36.;
const ITEM_HEIGHT: f32 = 26.;
const ITEM_TOP: Pixels = px(5.);
const LONGEST_TITLE: f32 = 200.;
const CLOSE_SIDE: f32 = 19.;
const CLOSE_GROWS: Pixels = px(CLOSE_SIDE + 4.);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Note {
    Failed(String),
    Quiet(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub key: ItemKey,
    pub place: Place,
    pub title: SharedString,
    pub note: Option<Note>,
}

impl TerminalTab {
    pub(super) fn shown_items(&self, cx: &Context<TerminalTab>) -> Vec<Item> {
        let info = self.info(cx);
        let terminals = self.terminals(cx).iter().map(|listed| {
            let cli = self.cli_of(listed, cx);
            let agent = cli.as_ref().map(|cli| cli.agent.clone());
            let title =
                cli.map_or_else(|| listed.terminal.title.clone(), |cli| cli.arm.to_string());
            Item {
                key: ItemKey::Terminal(listed.key.clone()),
                place: place_of(&listed.terminal.folder, info),
                title: title.into(),
                note: ending_of(listed).or(agent.map(Note::Quiet)),
            }
        });
        let failed = self.failed_starts().iter().map(|failed| Item {
            key: ItemKey::FailedStart(failed.number),
            place: place_of(&failed.folder, info),
            title: failed.title.clone().into(),
            note: None,
        });
        terminals.chain(failed).collect()
    }

    pub(super) fn row(&self, cx: &Context<TerminalTab>) -> impl IntoElement {
        let palette = cx.palette();
        let tab = cx.entity();
        div()
            .debug_selector(|| "terminal-row".to_string())
            .id("terminal-row")
            .flex_none()
            .h(px(HEIGHT))
            .px_3()
            .overflow_hidden()
            .bg(hsla(palette.subtle))
            .border_b_1()
            .border_color(hsla(palette.border))
            .child(
                canvas(
                    move |bounds, window, cx| {
                        tab.update(cx, |tab, cx| tab.lay_out_row(bounds, window, cx))
                    },
                    |_, elements, window, cx| {
                        for mut element in elements {
                            element.paint(window, cx);
                        }
                    },
                )
                .size_full(),
            )
    }

    fn lay_out_row(
        &self,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<TerminalTab>,
    ) -> Vec<AnyElement> {
        let picked = self.picked(cx);
        let items = self.shown_items(cx);
        let grown_place = items
            .iter()
            .position(|item| self.is_hovered(item) && Some(&item.key) != picked.as_ref());
        let picked_place = items
            .iter()
            .position(|item| Some(&item.key) == picked.as_ref());
        let mut chips: Vec<(AnyElement, Pixels)> = items
            .into_iter()
            .enumerate()
            .map(|(place, item)| {
                let chip = self.item(place, item, Some(place) == picked_place, cx);
                measured(chip, window, cx)
            })
            .collect();
        let (new_button, new_width) = measured(self.new_button(cx), window, cx);
        let (_, more_width) = measured(self.more_button(chips.len(), cx), window, cx);
        let mut widths: Vec<Pixels> = chips.iter().map(|(_, width)| *width).collect();
        if let Some(grown) = grown_place {
            widths[grown] -= CLOSE_GROWS;
        }
        let room = bounds.size.width - new_width - CLOSE_GROWS;
        let shown = places_that_fit(&widths, picked_place, room, more_width);
        let hidden = chips.len() - shown.len();

        let mut place = 0;
        chips.retain(|_| {
            place += 1;
            shown.contains(&(place - 1))
        });
        if hidden > 0 {
            chips.push(measured(self.more_button(hidden, cx), window, cx));
        }
        chips.push((new_button, new_width));
        place_side_by_side(chips, bounds, window, cx)
    }

    fn item(
        &self,
        place: usize,
        item: Item,
        is_picked: bool,
        cx: &Context<TerminalTab>,
    ) -> Stateful<Div> {
        let palette = cx.palette();
        let (role, color) = if is_picked {
            (TextRole::Button, palette.text)
        } else {
            (TextRole::Detail, palette.muted)
        };
        let is_hovered = self.is_hovered(&item);
        let (pick, hover) = (item.key.clone(), item.key.clone());
        div()
            .id(id_of(&item.key))
            .button_named(item.title.clone())
            .debug_selector(move || format!("terminal-item-{place}"))
            .flex()
            .flex_none()
            .items_center()
            .gap(px(6.))
            .h(px(ITEM_HEIGHT))
            .px(px(7.))
            .rounded(px(6.))
            .border_1()
            .border_color(gpui::transparent_black())
            .text_role(role, cx)
            .text_color(hsla(color))
            .whitespace_nowrap()
            .cursor_pointer()
            .when(is_hovered, |chip| chip.bg(hsla(palette.fill)))
            .when(is_picked, |chip| {
                chip.border_color(hsla(palette.border))
                    .bg(hsla(palette.background))
            })
            .on_hover(cx.listener(move |tab, is_over: &bool, _, cx| {
                tab.hover(&hover, *is_over, cx);
            }))
            .on_click(cx.listener(move |tab, _, _, cx| tab.pick(pick.clone(), cx)))
            .children(badge_unless_scratch(
                &item.place.badge,
                BadgeSize::Small,
                cx,
            ))
            .child(
                div()
                    .max_w(px(LONGEST_TITLE))
                    .truncate()
                    .child(item.title.clone()),
            )
            .children(
                item.note
                    .as_ref()
                    .map(|note| note_label(note, TextRole::Small, cx)),
            )
            .when(is_hovered || is_picked, |chip| {
                chip.child(
                    self.close_cross(&item.key, cx)
                        .debug_selector(move || format!("terminal-cross-{place}"))
                        .ml(px(2.))
                        .mr(px(-4.)),
                )
            })
    }

    fn is_hovered(&self, item: &Item) -> bool {
        self.menu.is_none() && self.hovered.as_ref() == Some(&item.key)
    }

    fn hover(&mut self, item: &ItemKey, is_over: bool, cx: &mut Context<TerminalTab>) {
        if is_over {
            self.hovered = Some(item.clone());
        } else if self.hovered.as_ref() == Some(item) {
            self.hovered = None;
        }
        cx.notify();
    }

    pub(super) fn close_cross(&self, item: &ItemKey, cx: &Context<TerminalTab>) -> Stateful<Div> {
        let item = item.clone();
        div()
            .id("close")
            .button_named(labels::CLOSE)
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .size(px(CLOSE_SIDE))
            .cursor_pointer()
            .on_click(cx.listener(move |tab, _, window, cx| {
                cx.stop_propagation();
                tab.close_menu(window, cx);
                tab.close_or_ask(&item, cx);
            }))
            .child(
                Icon::new(IconName::X)
                    .with_size(px(14.))
                    .text_color(hsla(cx.palette().muted)),
            )
    }

    fn more_button(&self, hidden: usize, cx: &Context<TerminalTab>) -> Stateful<Div> {
        self.menu_button(MenuKind::Terminals, labels::more_terminals(hidden), cx)
            .debug_selector(|| "more-terminals".to_string())
    }

    fn new_button(&self, cx: &Context<TerminalTab>) -> Stateful<Div> {
        self.menu_button(MenuKind::New, labels::PLUS_NEW.to_string(), cx)
            .debug_selector(|| "plus-new".to_string())
    }

    fn menu_button(
        &self,
        kind: MenuKind,
        label: String,
        cx: &Context<TerminalTab>,
    ) -> Stateful<Div> {
        let palette = cx.palette();
        let (fill, label_color) = (hsla(palette.fill), hsla(palette.label));
        let is_open = self.menu.as_ref().is_some_and(|menu| menu.kind == kind);
        div()
            .id(SharedString::from(label.clone()))
            .button_named(label.clone())
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .h(px(ITEM_HEIGHT))
            .px_2()
            .rounded(px(6.))
            .text_role(TextRole::Detail, cx)
            .text_color(hsla(palette.muted))
            .whitespace_nowrap()
            .cursor_pointer()
            .hover(move |style| style.bg(fill).text_color(label_color))
            .when(is_open, |button| button.bg(fill).text_color(label_color))
            .on_click(cx.listener(move |tab, _, window, cx| tab.open_menu(kind, window, cx)))
            .child(self.remember_place(kind))
            .child(label)
    }
}

fn measured(element: Stateful<Div>, window: &mut Window, cx: &mut App) -> (AnyElement, Pixels) {
    let mut element = element.into_any_element();
    let any_size = size(AvailableSpace::MaxContent, AvailableSpace::MaxContent);
    let width = element.layout_as_root(any_size, window, cx).width;
    (element, width)
}

fn place_side_by_side(
    elements: Vec<(AnyElement, Pixels)>,
    bounds: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
) -> Vec<AnyElement> {
    let mut left = bounds.left();
    elements
        .into_iter()
        .map(|(mut element, width)| {
            element.prepaint_at(point(left, bounds.top() + ITEM_TOP), window, cx);
            left += width + GAP;
            element
        })
        .collect()
}

fn id_of(item: &ItemKey) -> SharedString {
    match item {
        ItemKey::Terminal(key) => format!("terminal-{}-{}", key.takod_run, key.terminal.0).into(),
        ItemKey::FailedStart(number) => format!("failed-start-{number}").into(),
    }
}

fn ending_of(listed: &ListedTerminal) -> Option<Note> {
    if listed.ended_in_a_crash() {
        return Some(Note::Quiet(labels::ENDED.to_string()));
    }
    let exit = listed.terminal.exit?;
    let label = labels::short_exit(exit);
    Some(match exit {
        TerminalExit::Code(0) => Note::Quiet(label),
        TerminalExit::Code(_) | TerminalExit::Signal(_) => Note::Failed(label),
    })
}

pub fn note_label(note: &Note, role: TextRole, cx: &Context<TerminalTab>) -> Div {
    let palette = cx.palette();
    let (label, color) = match note {
        Note::Failed(label) => (label, palette.error),
        Note::Quiet(label) => (label, palette.muted),
    };
    div()
        .text_role(role, cx)
        .text_color(hsla(color))
        .child(label.clone())
}
