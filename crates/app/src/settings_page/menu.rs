use std::ops::Range;

use gpui::prelude::FluentBuilder;
use gpui::{
    App, AppContext, Context, Div, Entity, EventEmitter, FocusHandle, Focusable,
    InteractiveElement, IntoElement, KeyBinding, ParentElement, Render, Role, ScrollStrategy,
    SharedString, Stateful, StatefulInteractiveElement, Styled, Subscription,
    UniformListScrollHandle, Window, actions, div, px, uniform_list,
};
use gpui_component::input::{Input, InputEvent, InputState};

use crate::parts::menu::menu_box;
use crate::settings_page::labels;
use crate::theme::fonts::can_write_its_name;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

actions!(
    choice_menu,
    [SelectPrevious, SelectNext, PickChoice, CloseMenu]
);

pub const KEY_CONTEXT: &str = "ChoiceMenu";
const FIELD_CONTEXT: &str = "ChoiceMenu > Input";
const WIDTH: f32 = 180.;
const WIDTH_WITH_SEARCH: f32 = 218.;
const WIDTH_WITH_DETAILS: f32 = 360.;
const ROW_HEIGHT: f32 = 27.;
const MARK_WIDTH: f32 = 12.;
const DETAIL_LINE: f32 = 17.;
const MOST_ROWS_IN_VIEW: usize = 9;

pub fn bind_keys(cx: &mut App) {
    for context in [KEY_CONTEXT, FIELD_CONTEXT] {
        cx.bind_keys([
            KeyBinding::new("up", SelectPrevious, Some(context)),
            KeyBinding::new("down", SelectNext, Some(context)),
            KeyBinding::new("enter", PickChoice, Some(context)),
            KeyBinding::new("escape", CloseMenu, Some(context)),
        ]);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuEvent {
    Picked(usize),
    Closed,
}

impl EventEmitter<MenuEvent> for ChoiceMenu {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuKind {
    Plain,
    Fonts,
    LastOneApart,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Detail {
    pub text: SharedString,
    pub is_a_risk: bool,
    pub can_pick: bool,
}

struct Search {
    field: Entity<InputState>,
    _changes: Subscription,
}

pub struct ChoiceMenu {
    choices: Vec<SharedString>,
    picked: Vec<usize>,
    details: Vec<Detail>,
    heading: Option<SharedString>,
    width: f32,
    kind: MenuKind,
    search: Option<Search>,
    found: Vec<usize>,
    selected: usize,
    focus: FocusHandle,
    scroll: UniformListScrollHandle,
}

impl ChoiceMenu {
    pub fn new(
        choices: Vec<SharedString>,
        picked: impl IntoIterator<Item = usize>,
        kind: MenuKind,
        window: &mut Window,
        cx: &mut Context<ChoiceMenu>,
    ) -> ChoiceMenu {
        let search = (kind == MenuKind::Fonts).then(|| {
            let field = cx.new(|cx| InputState::new(window, cx).placeholder(labels::SEARCH_FONTS));
            let changes = cx.subscribe(&field, |menu, _, event, cx| {
                if matches!(event, InputEvent::Change) {
                    menu.look_again(cx);
                }
            });
            Search {
                field,
                _changes: changes,
            }
        });
        let picked: Vec<usize> = picked.into_iter().collect();
        let menu = ChoiceMenu {
            found: (0..choices.len()).collect(),
            choices,
            selected: picked.first().copied().unwrap_or_default(),
            picked,
            details: Vec::new(),
            heading: None,
            width: match kind {
                MenuKind::Plain | MenuKind::LastOneApart => WIDTH,
                MenuKind::Fonts => WIDTH_WITH_SEARCH,
            },
            kind,
            search,
            focus: cx.focus_handle(),
            scroll: UniformListScrollHandle::new(),
        };
        menu.scroll
            .scroll_to_item(menu.selected, ScrollStrategy::Center);
        menu
    }

    pub fn with_heading(mut self, heading: Option<String>) -> ChoiceMenu {
        self.heading = heading.map(SharedString::from);
        self
    }

    pub fn with_details(mut self, details: Vec<Detail>) -> ChoiceMenu {
        self.details = details;
        self.width = WIDTH_WITH_DETAILS;
        self
    }

    pub fn with_width(mut self, width: f32) -> ChoiceMenu {
        self.width = width;
        self
    }

    fn query(&self, cx: &App) -> String {
        self.search
            .as_ref()
            .map(|search| search.field.read(cx).value().trim().to_string())
            .unwrap_or_default()
    }

    fn look_again(&mut self, cx: &mut Context<ChoiceMenu>) {
        self.found = matching(&self.choices, &self.query(cx));
        self.select(0, cx);
        cx.notify();
    }

    fn select(&mut self, row: usize, cx: &mut Context<ChoiceMenu>) {
        if self.selected != row {
            self.selected = row;
            cx.notify();
        }
    }

    fn move_selection(&mut self, step: isize, cx: &mut Context<ChoiceMenu>) {
        if self.found.is_empty() {
            return;
        }
        let row = (self.selected as isize + step).rem_euclid(self.found.len() as isize) as usize;
        if row < self.rows_in_the_list() {
            self.scroll.scroll_to_item(row, ScrollStrategy::Nearest);
        }
        self.select(row, cx);
    }

    fn pick(&self, row: usize, cx: &mut Context<ChoiceMenu>) {
        let Some(&choice) = self.found.get(row) else {
            return;
        };
        if self
            .details
            .get(choice)
            .is_none_or(|detail| detail.can_pick)
        {
            cx.emit(MenuEvent::Picked(choice));
        }
    }

    fn row(&self, row: usize, cx: &Context<ChoiceMenu>) -> Option<Stateful<Div>> {
        let choice = *self.found.get(row)?;
        let label = self.choices.get(choice)?.clone();
        let palette = cx.palette();
        let selector = format!("choice-{label}");
        let is_picked = self.picked.contains(&choice);
        let is_in_its_own_font = self.kind == MenuKind::Fonts && can_write_its_name(&label);
        let has_its_mark_first = self.kind == MenuKind::LastOneApart;
        let mark = is_picked.then(|| {
            div()
                .flex_none()
                .text_color(hsla(palette.tako_blue_text))
                .child("✓")
        });
        let mark_first = has_its_mark_first.then(|| {
            div()
                .flex_none()
                .w(px(MARK_WIDTH))
                .text_color(hsla(palette.text))
                .children(is_picked.then_some("✓"))
        });
        let line = div()
            .id(("choice", choice))
            .debug_selector(move || selector)
            .role(Role::ListBoxOption)
            .aria_label(label.clone())
            .aria_selected(is_picked)
            .flex()
            .flex_none()
            .w_full()
            .items_center()
            .gap_2()
            .h(px(ROW_HEIGHT))
            .px_2()
            .rounded(px(5.))
            .text_role(TextRole::Detail, cx)
            .text_color(hsla(palette.text))
            .cursor_pointer()
            .on_mouse_move(cx.listener(move |menu, _, _, cx| menu.select(row, cx)))
            .on_click(cx.listener(move |menu, _, _, cx| menu.pick(row, cx)))
            .children(mark_first)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .when(has_its_mark_first && is_picked, |name| {
                        name.text_role(TextRole::Label, cx)
                    })
                    .when(is_in_its_own_font, |name| name.font_family(label.clone()))
                    .child(label),
            )
            .children(mark.filter(|_| !has_its_mark_first));
        Some(if self.selected == row {
            line.bg(hsla(palette.fill))
        } else {
            line
        })
    }

    fn row_with_details(
        &self,
        choice: usize,
        detail: &Detail,
        cx: &Context<ChoiceMenu>,
    ) -> Option<Stateful<Div>> {
        let label = self.choices.get(choice)?.clone();
        let palette = cx.palette();
        let selector = format!("choice-{label}");
        let is_picked = self.picked.contains(&choice);
        let (name_role, name_color) = match (is_picked, detail.can_pick) {
            (true, _) => (TextRole::Label, palette.text),
            (false, true) => (TextRole::Body, palette.text),
            (false, false) => (TextRole::Body, palette.faint),
        };
        let detail_color = if detail.is_a_risk {
            palette.soon
        } else {
            palette.muted
        };
        let name = div()
            .flex()
            .items_center()
            .justify_between()
            .text_role(name_role, cx)
            .text_color(hsla(name_color))
            .child(label.clone())
            .children(is_picked.then(|| div().text_color(hsla(palette.tako_blue_text)).child("✓")));
        let line = div()
            .id(("choice", choice))
            .debug_selector(move || selector)
            .role(Role::ListBoxOption)
            .aria_label(label)
            .aria_selected(is_picked)
            .flex()
            .flex_none()
            .flex_col()
            .w_full()
            .px_2()
            .py(px(7.))
            .rounded(px(6.))
            .when(detail.can_pick, |line| line.cursor_pointer())
            .on_mouse_move(cx.listener(move |menu, _, _, cx| menu.select(choice, cx)))
            .on_click(cx.listener(move |menu, _, _, cx| menu.pick(choice, cx)))
            .child(name)
            .child(
                div()
                    .text_role(TextRole::Detail, cx)
                    .line_height(px(DETAIL_LINE))
                    .text_color(hsla(detail_color))
                    .child(detail.text.clone()),
            );
        Some(if self.selected == choice {
            line.bg(hsla(palette.fill))
        } else {
            line
        })
    }

    fn list_with_details(&self, cx: &Context<ChoiceMenu>) -> Div {
        let rows = self.details.iter().enumerate();
        div()
            .flex()
            .flex_col()
            .children(rows.filter_map(|(choice, detail)| self.row_with_details(choice, detail, cx)))
    }

    fn rows_in_the_list(&self) -> usize {
        match self.kind {
            MenuKind::LastOneApart => self.found.len().saturating_sub(1),
            MenuKind::Plain | MenuKind::Fonts => self.found.len(),
        }
    }

    fn row_apart(&self, cx: &Context<ChoiceMenu>) -> Option<Div> {
        let row = self.rows_in_the_list();
        Some(
            div()
                .flex_none()
                .mt(px(5.))
                .pt(px(5.))
                .border_t_1()
                .border_color(hsla(cx.palette().border))
                .child(self.row(row, cx)?),
        )
    }

    fn list(&self, cx: &Context<ChoiceMenu>) -> impl IntoElement {
        let rows = self.rows_in_the_list();
        let rows_in_view = rows.min(MOST_ROWS_IN_VIEW);
        uniform_list(
            "choices",
            rows,
            cx.processor(|menu, rows: Range<usize>, _, cx| {
                rows.filter_map(|row| menu.row(row, cx)).collect()
            }),
        )
        .track_scroll(&self.scroll)
        .h(px(ROW_HEIGHT * rows_in_view as f32))
    }

    fn search_field(&self, search: &Search, cx: &App) -> Div {
        let palette = cx.palette();
        div()
            .debug_selector(|| "choice-search".to_string())
            .flex()
            .flex_none()
            .items_center()
            .h(px(28.))
            .mb(px(6.))
            .px(px(10.))
            .rounded(px(6.))
            .border_1()
            .border_color(hsla(palette.border_strong))
            .bg(hsla(palette.background))
            .child(
                Input::new(&search.field)
                    .appearance(false)
                    .p_0()
                    .text_role(TextRole::Detail, cx),
            )
    }

    fn no_match(&self, cx: &App) -> Div {
        div()
            .debug_selector(|| "no-choice-matches".to_string())
            .px_2()
            .py(px(6.))
            .truncate()
            .text_role(TextRole::Detail, cx)
            .text_color(hsla(cx.palette().muted))
            .child(labels::no_font_matches(&self.query(cx)))
    }
}

fn matching(choices: &[SharedString], query: &str) -> Vec<usize> {
    let query = query.to_lowercase();
    let has_every_word = |choice: &SharedString| {
        let choice = choice.to_lowercase();
        query.split_whitespace().all(|word| choice.contains(word))
    };
    choices
        .iter()
        .enumerate()
        .filter(|(_, choice)| has_every_word(choice))
        .map(|(index, _)| index)
        .collect()
}

impl Focusable for ChoiceMenu {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        match &self.search {
            Some(search) => search.field.focus_handle(cx),
            None => self.focus.clone(),
        }
    }
}

impl Render for ChoiceMenu {
    fn render(&mut self, _: &mut Window, cx: &mut Context<ChoiceMenu>) -> impl IntoElement {
        let heading = self.heading.clone().map(|heading| {
            div()
                .flex_none()
                .px_2()
                .py(px(6.))
                .truncate()
                .text_role(TextRole::Section, cx)
                .text_color(hsla(cx.palette().muted))
                .child(heading)
        });
        menu_box("choice-menu", self.width, cx)
            .role(Role::ListBox)
            .key_context(KEY_CONTEXT)
            .track_focus(&self.focus)
            .on_action(cx.listener(|menu, _: &SelectPrevious, _, cx| menu.move_selection(-1, cx)))
            .on_action(cx.listener(|menu, _: &SelectNext, _, cx| menu.move_selection(1, cx)))
            .on_action(cx.listener(|menu, _: &PickChoice, _, cx| menu.pick(menu.selected, cx)))
            .on_action(cx.listener(|_, _: &CloseMenu, _, cx| cx.emit(MenuEvent::Closed)))
            .on_mouse_down_out(cx.listener(|_, _, _, cx| cx.emit(MenuEvent::Closed)))
            .children(heading)
            .children(
                self.search
                    .as_ref()
                    .map(|search| self.search_field(search, cx)),
            )
            .child(if self.found.is_empty() {
                self.no_match(cx).into_any_element()
            } else if !self.details.is_empty() {
                self.list_with_details(cx).into_any_element()
            } else {
                self.list(cx).into_any_element()
            })
            .children(self.row_apart(cx))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_search_keeps_the_choices_that_have_every_word() {
        let fonts = ["Helvetica", "Helvetica Neue", "Inter"].map(SharedString::from);
        assert_eq!(matching(&fonts, "helv"), [0, 1]);
        assert_eq!(matching(&fonts, "neue helv"), [1]);
        assert_eq!(matching(&fonts, ""), [0, 1, 2]);
        assert!(matching(&fonts, "comic").is_empty());
    }
}
