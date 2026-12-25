use gpui::{
    Action, Context, InteractiveElement, IntoElement, ParentElement, Pixels, Styled, Window, div,
    px,
};
use tako_protocol::repo_or_folder::RepoOrFolder;

use super::PaletteView;
use super::text::Switches;
use crate::actions::{SearchSymbols, SearchText};
use crate::labels;
use crate::labels::symbol_search::symbols_in;
use crate::labels::text_search::{CLOSE_HINT, TEXT_SEARCH};
use crate::palette::instead::Message;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const MESSAGE_HEIGHT: Pixels = px(76.);
const FINDING_HEIGHT: Pixels = px(45.);
pub(super) const SIDE: Pixels = px(18.);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OnlyGroup {
    Symbols,
    Text,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum GroupsShown {
    Every,
    Symbols,
    Text(Switches),
}

impl OnlyGroup {
    pub(super) fn that_shows_with(action: &dyn Action) -> Option<OnlyGroup> {
        if action.partial_eq(&SearchSymbols) {
            Some(OnlyGroup::Symbols)
        } else if action.partial_eq(&SearchText) {
            Some(OnlyGroup::Text)
        } else {
            None
        }
    }

    fn placeholder(self, own: RepoOrFolder) -> &'static str {
        match self {
            OnlyGroup::Symbols => symbols_in(own),
            OnlyGroup::Text => TEXT_SEARCH,
        }
    }

    fn at_first(self) -> GroupsShown {
        match self {
            OnlyGroup::Symbols => GroupsShown::Symbols,
            OnlyGroup::Text => GroupsShown::Text(Switches::default()),
        }
    }
}

impl GroupsShown {
    pub(super) fn only(self) -> Option<OnlyGroup> {
        match self {
            GroupsShown::Every => None,
            GroupsShown::Symbols => Some(OnlyGroup::Symbols),
            GroupsShown::Text(_) => Some(OnlyGroup::Text),
        }
    }

    pub(super) fn has(self, group: OnlyGroup) -> bool {
        self.only().is_none_or(|only| only == group)
    }

    pub(super) fn switches(self) -> Option<Switches> {
        match self {
            GroupsShown::Text(switches) => Some(switches),
            GroupsShown::Every | GroupsShown::Symbols => None,
        }
    }
}

impl PaletteView {
    pub fn show_only(
        &mut self,
        group: OnlyGroup,
        window: &mut Window,
        cx: &mut Context<PaletteView>,
    ) {
        if self.groups_shown.only() == Some(group) {
            return;
        }
        self.groups_shown = group.at_first();
        self.folder_list = None;
        let placeholder = group.placeholder(self.repo_or_folder(cx));
        self.field.update(cx, |field, cx| {
            field.set_placeholder(placeholder, window, cx);
            field.focus(window, cx);
        });
        self.query_changed(cx);
    }

    pub(super) fn waits_for_the_newest_answer(&mut self) -> bool {
        let has_the_newest = match self.groups_shown {
            GroupsShown::Every => true,
            GroupsShown::Symbols => self.symbols.has_the_newest(),
            GroupsShown::Text(_) => self.text.has_the_newest(),
        };
        self.enter_waits_for_the_answer = !has_the_newest && !self.you_picked_the_row;
        self.enter_waits_for_the_answer
    }

    pub(super) fn show_the_first_of_the_new_rows(&mut self, cx: &mut Context<PaletteView>) {
        self.you_picked_the_row = false;
        self.list_rows(cx);
        self.selected = self.first_row();
        self.scroll.to_the_top();
        cx.notify();
    }
}

pub(super) fn render_message(message: Message, cx: &Context<PaletteView>) -> impl IntoElement {
    let palette = cx.palette();
    div()
        .debug_selector(|| "palette-message".to_string())
        .flex()
        .flex_col()
        .flex_none()
        .gap(px(5.))
        .h(MESSAGE_HEIGHT)
        .px(SIDE)
        .pt(px(20.))
        .child(
            div()
                .truncate()
                .text_role(TextRole::Body, cx)
                .text_color(hsla(palette.text))
                .child(message.title),
        )
        .children(message.detail.map(|detail| {
            div()
                .truncate()
                .text_role(TextRole::Detail, cx)
                .text_color(hsla(palette.muted))
                .child(detail)
        }))
}

pub(super) fn render_finding(text: &'static str, cx: &Context<PaletteView>) -> impl IntoElement {
    div()
        .debug_selector(|| "palette-finding".to_string())
        .flex()
        .flex_none()
        .items_center()
        .h(FINDING_HEIGHT)
        .px(SIDE)
        .text_role(TextRole::Detail, cx)
        .text_color(hsla(cx.palette().muted))
        .child(text)
}

pub(super) fn footer_hints(has_a_row: bool) -> Vec<&'static str> {
    if has_a_row {
        vec![labels::MOVE_HINT, labels::OPEN_HINT]
    } else {
        vec![CLOSE_HINT]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_search_says_where_it_looks_for_symbols() {
        let shown = |own| OnlyGroup::Symbols.placeholder(own);
        assert_eq!(shown(RepoOrFolder::Repo), "Symbols in the repo");
        assert_eq!(shown(RepoOrFolder::Folder), "Symbols in the folder");
    }
}
