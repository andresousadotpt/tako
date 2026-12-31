use gpui::prelude::FluentBuilder;
use gpui::{
    App, AppContext, Context, Div, Entity, EventEmitter, FocusHandle, Focusable,
    InteractiveElement, IntoElement, ParentElement, Render, Role, ScrollHandle, SharedString,
    Stateful, StatefulInteractiveElement, Styled, Subscription, Window, div, px,
};
use gpui_component::input::{Input, InputEvent, InputState};
use tako_protocol::storage::RepoId;

use crate::labels::notes as labels;
use crate::parts::menu::menu_box;
use crate::parts::repo_badge::{BadgeSize, repo_badge};
use crate::settings_page::menu::{CloseMenu, KEY_CONTEXT, PickChoice, SelectNext, SelectPrevious};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const ROW_HEIGHT: f32 = 30.;
const TALLEST: f32 = 330.;
const SIDE: f32 = 8.;

pub enum PickEvent {
    Picked(usize),
    Typed(String),
    Closed,
}

impl EventEmitter<PickEvent> for PickMenu {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PickRow {
    pub badge: Option<RepoId>,
    pub label: SharedString,
    pub right: SharedString,
    pub is_on: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Line {
    Heading(SharedString),
    Pick(PickRow),
    Says(SharedString),
}

struct Search {
    field: Entity<InputState>,
    _changes: Subscription,
}

pub struct PickMenu {
    lines: Vec<Line>,
    selected: usize,
    width: f32,
    search: Option<Search>,
    focus: FocusHandle,
    scroll: ScrollHandle,
}

impl PickMenu {
    pub fn new(lines: Vec<Line>, width: f32, cx: &mut Context<PickMenu>) -> PickMenu {
        let on = picks(&lines).position(|row| row.is_on);
        PickMenu {
            selected: on.unwrap_or_default(),
            lines,
            width,
            search: None,
            focus: cx.focus_handle(),
            scroll: ScrollHandle::new(),
        }
    }

    pub fn with_search(mut self, window: &mut Window, cx: &mut Context<PickMenu>) -> PickMenu {
        let field = cx.new(|cx| InputState::new(window, cx).placeholder(labels::SEARCH));
        let changes = cx.subscribe(&field, |_, field, event, cx| {
            if matches!(event, InputEvent::Change) {
                let typed = field.read(cx).value().trim().to_string();
                cx.emit(PickEvent::Typed(typed));
            }
        });
        self.search = Some(Search {
            field,
            _changes: changes,
        });
        self
    }

    pub fn show(&mut self, lines: Vec<Line>, cx: &mut Context<PickMenu>) {
        self.lines = lines;
        self.selected = 0;
        cx.notify();
    }

    fn select(&mut self, pick: usize, cx: &mut Context<PickMenu>) {
        if self.selected != pick {
            self.selected = pick;
            cx.notify();
        }
    }

    fn move_selection(&mut self, step: isize, cx: &mut Context<PickMenu>) {
        let count = picks(&self.lines).count() as isize;
        if count == 0 {
            return;
        }
        let pick = (self.selected as isize + step).rem_euclid(count) as usize;
        let mut rows = self.lines.iter().enumerate();
        let line = rows
            .by_ref()
            .filter(|(_, line)| matches!(line, Line::Pick(_)))
            .nth(pick);
        if let Some((line, _)) = line {
            self.scroll.scroll_to_item(line);
        }
        self.select(pick, cx);
    }

    fn pick(&self, pick: usize, cx: &mut Context<PickMenu>) {
        if pick < picks(&self.lines).count() {
            cx.emit(PickEvent::Picked(pick));
        }
    }

    fn search_field(&self, search: &Search, window: &Window, cx: &App) -> Div {
        let palette = cx.palette();
        let has_focus = search.field.focus_handle(cx).is_focused(window);
        let border = if has_focus {
            palette.active
        } else {
            palette.border_strong
        };
        div()
            .debug_selector(|| "search-links".to_string())
            .flex()
            .flex_none()
            .items_center()
            .h(px(ROW_HEIGHT))
            .mb(px(6.))
            .px(px(10.))
            .rounded(px(6.))
            .border_1()
            .border_color(hsla(border))
            .bg(hsla(palette.background))
            .child(
                Input::new(&search.field)
                    .appearance(false)
                    .p_0()
                    .text_role(TextRole::Body, cx),
            )
    }

    fn row(&self, pick: usize, row: &PickRow, cx: &Context<PickMenu>) -> Stateful<Div> {
        let palette = cx.palette();
        let selector = format!("pick-{}", row.label);
        let badge = row.badge.as_ref();
        let mark = row
            .is_on
            .then(|| div().text_color(hsla(palette.success)).child("✓"));
        div()
            .id(("pick", pick))
            .debug_selector(move || selector)
            .role(Role::ListBoxOption)
            .aria_label(row.label.clone())
            .aria_selected(row.is_on)
            .flex()
            .flex_none()
            .items_center()
            .gap(px(6.))
            .h(px(ROW_HEIGHT))
            .px(px(SIDE))
            .rounded(px(6.))
            .text_role(TextRole::Body, cx)
            .text_color(hsla(palette.text))
            .cursor_pointer()
            .when(self.selected == pick, |line| line.bg(hsla(palette.fill)))
            .on_mouse_move(cx.listener(move |menu, _, _, cx| menu.select(pick, cx)))
            .on_click(cx.listener(move |menu, _, _, cx| menu.pick(pick, cx)))
            .children(mark)
            .children(badge.map(|repo| repo_badge(&repo.0, BadgeSize::Medium, cx)))
            .child(div().flex_1().min_w_0().truncate().child(row.label.clone()))
            .child(
                div()
                    .flex_none()
                    .text_role(TextRole::Detail, cx)
                    .text_color(hsla(palette.muted))
                    .child(row.right.clone()),
            )
    }

    fn rows(&self, cx: &Context<PickMenu>) -> Vec<Stateful<Div>> {
        let mut next_pick = 0;
        let rows = self.lines.iter().enumerate().map(|(place, line)| {
            let quiet = |text: &SharedString, role: TextRole| {
                div()
                    .id(("line", place))
                    .flex()
                    .flex_none()
                    .items_center()
                    .px(px(SIDE))
                    .text_role(role, cx)
                    .text_color(hsla(cx.palette().muted))
                    .child(text.clone())
            };
            match line {
                Line::Heading(text) => quiet(text, TextRole::Section).h(px(25.)),
                Line::Says(text) => quiet(text, TextRole::Body).min_h(px(ROW_HEIGHT)),
                Line::Pick(row) => {
                    next_pick += 1;
                    self.row(next_pick - 1, row, cx)
                }
            }
        });
        rows.collect()
    }
}

fn picks(lines: &[Line]) -> impl Iterator<Item = &PickRow> {
    lines.iter().filter_map(|line| match line {
        Line::Pick(row) => Some(row),
        Line::Heading(_) | Line::Says(_) => None,
    })
}

impl Focusable for PickMenu {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        match &self.search {
            Some(search) => search.field.focus_handle(cx),
            None => self.focus.clone(),
        }
    }
}

impl Render for PickMenu {
    fn render(&mut self, window: &mut Window, cx: &mut Context<PickMenu>) -> impl IntoElement {
        let search = self.search.as_ref();
        let search = search.map(|search| self.search_field(search, window, cx));
        menu_box("pick-menu", self.width, cx)
            .role(Role::ListBox)
            .key_context(KEY_CONTEXT)
            .track_focus(&self.focus)
            .on_action(cx.listener(|menu, _: &SelectPrevious, _, cx| menu.move_selection(-1, cx)))
            .on_action(cx.listener(|menu, _: &SelectNext, _, cx| menu.move_selection(1, cx)))
            .on_action(cx.listener(|menu, _: &PickChoice, _, cx| menu.pick(menu.selected, cx)))
            .on_action(cx.listener(|_, _: &CloseMenu, _, cx| cx.emit(PickEvent::Closed)))
            .on_mouse_down_out(cx.listener(|_, _, _, cx| cx.emit(PickEvent::Closed)))
            .children(search)
            .child(
                div()
                    .id("pick-rows")
                    .flex()
                    .flex_col()
                    .max_h(px(TALLEST))
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .children(self.rows(cx)),
            )
    }
}
