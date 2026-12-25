use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use gpui::prelude::FluentBuilder;
use gpui::{
    Anchor, AnyElement, Bounds, Context, Div, FocusHandle, InteractiveElement, IntoElement,
    KeyDownEvent, MouseDownEvent, ParentElement, Pixels, Stateful, StatefulInteractiveElement,
    Styled, Window, anchored, canvas, deferred, div, point, px,
};

use super::TerminalTab;
use super::places::{Place, session_folders, worktrees};
use super::row::{Item, note_label};
use crate::labels;
use crate::parts::menu::menu_box;
use crate::parts::repo_badge::{BadgeSize, badge_unless_scratch};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const FOLDERS_WIDTH: f32 = 430.;
const TERMINALS_WIDTH: f32 = 310.;
const ROW_HEIGHT: f32 = 30.;
const LONGEST: f32 = 13.5 * ROW_HEIGHT;
const UNDER_THE_BUTTON: Pixels = px(6.);
const WINDOW_MARGIN: Pixels = px(20.);
const PRIORITY: usize = 200;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MenuKind {
    New,
    OtherFolders,
    Terminals,
}

pub struct OpenMenu {
    pub kind: MenuKind,
    hovered: Option<usize>,
    focus: FocusHandle,
    focus_before: Option<FocusHandle>,
}

pub type ButtonPlaces = Rc<RefCell<HashMap<MenuKind, Bounds<Pixels>>>>;

struct RowText {
    badge: String,
    name: String,
    detail: String,
}

impl TerminalTab {
    pub(super) fn open_menu(
        &mut self,
        kind: MenuKind,
        window: &mut Window,
        cx: &mut Context<TerminalTab>,
    ) {
        let focus = cx.focus_handle();
        let focus_before = window.focused(cx);
        focus.focus(window, cx);
        self.menu = Some(OpenMenu {
            kind,
            hovered: None,
            focus,
            focus_before,
        });
        cx.notify();
    }

    pub fn close_menu(&mut self, window: &mut Window, cx: &mut Context<TerminalTab>) {
        let Some(menu) = self.menu.take() else {
            return;
        };
        self.hovered = None;
        if let Some(attachment) = &self.attachment {
            let terminal = attachment.view.read(cx).focus_handle().clone();
            terminal.focus(window, cx);
        } else if let Some(before) = menu.focus_before {
            before.focus(window, cx);
        }
        cx.notify();
    }

    pub(super) fn remember_place(&self, kind: MenuKind) -> impl IntoElement {
        let places = Rc::clone(&self.button_places);
        canvas(
            move |bounds, _, _| places.borrow_mut().insert(kind, bounds),
            |_, _, _, _| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
    }

    pub(super) fn has_other_folders(&self, cx: &Context<TerminalTab>) -> bool {
        self.folder_groups(MenuKind::OtherFolders, cx)
            .iter()
            .any(|(_, places)| !places.is_empty())
    }

    pub(super) fn menu(
        &self,
        window: &Window,
        cx: &Context<TerminalTab>,
    ) -> Option<Vec<AnyElement>> {
        let menu = self.menu.as_ref()?;
        let button = self.button_places.borrow().get(&menu.kind).copied()?;
        let card = match menu.kind {
            MenuKind::New | MenuKind::OtherFolders => self.folders_card(menu, cx),
            MenuKind::Terminals => self.terminals_card(menu, cx),
        };
        let area = window.viewport_size();
        let behind = div()
            .id("terminal-menu-behind")
            .w(area.width)
            .h(area.height)
            .occlude()
            .on_any_mouse_down(cx.listener(|tab, _: &MouseDownEvent, window, cx| {
                tab.close_menu(window, cx);
            }));
        Some(vec![
            deferred(anchored().position(point(px(0.), px(0.))).child(behind))
                .with_priority(PRIORITY)
                .into_any_element(),
            deferred(
                anchored()
                    .attach(button, Anchor::BottomLeft)
                    .anchor(Anchor::TopLeft)
                    .offset(point(px(0.), UNDER_THE_BUTTON))
                    .snap_to_window_with_margin(WINDOW_MARGIN)
                    .child(card),
            )
            .with_priority(PRIORITY + 1)
            .into_any_element(),
        ])
    }

    fn hover_row(&mut self, place: usize, is_over: bool, cx: &mut Context<TerminalTab>) {
        let Some(menu) = &mut self.menu else {
            return;
        };
        if is_over {
            menu.hovered = Some(place);
        } else if menu.hovered == Some(place) {
            menu.hovered = None;
        }
        cx.notify();
    }

    fn folder_groups(
        &self,
        kind: MenuKind,
        cx: &Context<TerminalTab>,
    ) -> [(&'static str, Vec<Place>); 2] {
        let Some(info) = self.info(cx) else {
            return [
                (labels::SESSION_FOLDERS, Vec::new()),
                (labels::WORKTREES_OF_THE_ARMS, Vec::new()),
            ];
        };
        let left_out = usize::from(kind == MenuKind::OtherFolders);
        let folders = session_folders(info).into_iter().skip(left_out).collect();
        [
            (labels::SESSION_FOLDERS, folders),
            (labels::WORKTREES_OF_THE_ARMS, worktrees(info)),
        ]
    }

    fn folders_card(&self, menu: &OpenMenu, cx: &Context<TerminalTab>) -> AnyElement {
        let mut row = 0;
        let mut groups: Vec<AnyElement> = Vec::new();
        for (head, places) in self.folder_groups(menu.kind, cx) {
            if places.is_empty() {
                continue;
            }
            let rows: Vec<AnyElement> = places
                .into_iter()
                .map(|place| {
                    row += 1;
                    self.folder_row(row - 1, place, menu, cx)
                })
                .collect();
            groups.push(group(head, rows, !groups.is_empty(), cx).into_any_element());
        }
        card(FOLDERS_WIDTH, menu, cx)
            .p_0()
            .children(groups)
            .into_any_element()
    }

    fn folder_row(
        &self,
        place: usize,
        folder: Place,
        menu: &OpenMenu,
        cx: &Context<TerminalTab>,
    ) -> AnyElement {
        let text = RowText {
            badge: folder.badge,
            name: folder.name,
            detail: folder.detail,
        };
        menu_row(place, text, menu, cx)
            .debug_selector(move || format!("folder-row-{place}"))
            .on_click(cx.listener(move |tab, _, window, cx| {
                tab.close_menu(window, cx);
                tab.open(folder.folder.clone(), cx);
            }))
            .into_any_element()
    }

    fn terminals_card(&self, menu: &OpenMenu, cx: &Context<TerminalTab>) -> AnyElement {
        let picked = self.picked(cx);
        let rows = self
            .shown_items(cx)
            .into_iter()
            .enumerate()
            .map(|(place, item)| {
                let is_picked = picked.as_ref() == Some(&item.key);
                self.terminal_row(place, item, is_picked, menu, cx)
            });
        card(TERMINALS_WIDTH, menu, cx)
            .p(px(5.))
            .children(rows)
            .into_any_element()
    }

    fn terminal_row(
        &self,
        place: usize,
        item: Item,
        is_picked: bool,
        menu: &OpenMenu,
        cx: &Context<TerminalTab>,
    ) -> Stateful<Div> {
        let text = RowText {
            badge: item.place.badge.clone(),
            name: item.title.to_string(),
            detail: item.place.name.clone(),
        };
        let key = item.key.clone();
        menu_row(place, text, menu, cx)
            .debug_selector(move || format!("terminal-row-{place}"))
            .on_click(cx.listener(move |tab, _, window, cx| {
                tab.close_menu(window, cx);
                tab.pick(key.clone(), cx);
            }))
            .child(div().flex_1())
            .children(self.row_end(place, &item, is_picked, menu, cx))
    }

    fn row_end(
        &self,
        place: usize,
        item: &Item,
        is_picked: bool,
        menu: &OpenMenu,
        cx: &Context<TerminalTab>,
    ) -> Option<AnyElement> {
        if menu.hovered == Some(place) {
            let cross = self
                .close_cross(&item.key, cx)
                .debug_selector(move || format!("terminal-row-cross-{place}"))
                .mr(px(-4.));
            return Some(cross.into_any_element());
        }
        if is_picked {
            let check = div()
                .text_role(TextRole::Button, cx)
                .text_color(hsla(cx.palette().tako_blue_text))
                .child("✓");
            return Some(check.into_any_element());
        }
        let note = item.note.as_ref()?;
        Some(note_label(note, TextRole::Detail, cx).into_any_element())
    }
}

fn card(width: f32, menu: &OpenMenu, cx: &Context<TerminalTab>) -> Stateful<Div> {
    menu_box("terminal-menu", width, cx)
        .track_focus(&menu.focus)
        .on_key_down(cx.listener(|tab, event: &KeyDownEvent, window, cx| {
            if event.keystroke.key == "escape" {
                tab.close_menu(window, cx);
            }
        }))
        .max_h(px(LONGEST))
        .overflow_y_scroll()
}

fn group(
    head: &'static str,
    rows: Vec<AnyElement>,
    has_line: bool,
    cx: &Context<TerminalTab>,
) -> Div {
    let palette = cx.palette();
    div()
        .flex()
        .flex_col()
        .flex_none()
        .px(px(5.))
        .pb(px(3.))
        .when(has_line, |group| {
            group.border_t_1().border_color(hsla(palette.border))
        })
        .child(
            div()
                .px_2()
                .pt(px(11.))
                .pb(px(4.))
                .text_role(TextRole::Section, cx)
                .text_color(hsla(palette.muted))
                .child(head),
        )
        .children(rows)
}

fn menu_row(
    place: usize,
    text: RowText,
    menu: &OpenMenu,
    cx: &Context<TerminalTab>,
) -> Stateful<Div> {
    let palette = cx.palette();
    let is_hovered = menu.hovered == Some(place);
    let detail_color = if is_hovered {
        palette.label
    } else {
        palette.muted
    };
    div()
        .id(("terminal-menu-row", place))
        .flex()
        .flex_none()
        .items_center()
        .gap_2()
        .h(px(ROW_HEIGHT))
        .px_2()
        .rounded(px(6.))
        .cursor_pointer()
        .when(is_hovered, |row| row.bg(hsla(palette.fill)))
        .on_hover(cx.listener(move |tab, is_over: &bool, _, cx| {
            tab.hover_row(place, *is_over, cx);
        }))
        .children(badge_unless_scratch(&text.badge, BadgeSize::Medium, cx))
        .child(
            div()
                .min_w_0()
                .truncate()
                .text_role(TextRole::Body, cx)
                .text_color(hsla(palette.text))
                .child(text.name),
        )
        .child(
            div()
                .min_w_0()
                .truncate()
                .text_role(TextRole::Detail, cx)
                .text_color(hsla(detail_color))
                .child(text.detail),
        )
}
