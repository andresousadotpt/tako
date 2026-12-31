use gpui::prelude::FluentBuilder;
use gpui::{
    App, Context, Div, InteractiveElement, IntoElement, ParentElement, Render, Stateful,
    StatefulInteractiveElement, Styled, Window, div, px,
};
use gpui_component::input::Input;
use gpui_component::{Icon, Sizable};
use gpui_kit_assets::IconName;
use tako_protocol::storage::RepoId;

use super::dial::dial_pill;
use super::list::{RepoRow, Sort};
use super::menus::MenuOf;
use super::trouble::Trouble;
use super::{ReposPage, labels};
use crate::parts::button::{is_a_stop_for_tab, text_button};
use crate::parts::repo_badge::{BadgeSize, repo_badge};
use crate::session_view::is_narrow;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const PADDING: f32 = 32.;
const FIELD_HEIGHT: f32 = 28.;
const LIST_WIDTH: f32 = 560.;
const PANEL_WIDTH: f32 = 528.;
const ROW_HEIGHT: f32 = 63.;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Look {
    BesideThePanel,
    Alone,
}

impl Render for ReposPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<ReposPage>) -> impl IntoElement {
        self.focus_a_card_you_came_back_to(window, cx);
        let rows = self.rows(cx);
        let page = div()
            .debug_selector(|| "repos-page".to_string())
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .w_full()
            .pt(px(28.))
            .px(px(PADDING));
        if let Some(why) = &self.cant_list {
            let trouble = self
                .trouble_box(Trouble::cant_list(why), cx)
                .debug_selector(|| "cant-list-repos".to_string());
            return page.child(head(cx)).child(in_the_list_column(trouble));
        }
        if self.repos(cx).is_empty() {
            return page
                .child(head(cx))
                .child(in_the_list_column(self.no_repos_yet(cx)));
        }
        let page = page.children(self.card_over_the_page(cx));
        if !is_narrow(window) {
            let shown = self.shown_in_the_panel(&rows);
            let list = self.list_column(&rows, shown, Look::BesideThePanel, cx);
            let panel = shown.map(|row| self.panel_column(row, cx));
            return page
                .child(head(cx))
                .child(columns().child(list).children(panel));
        }
        match self.opened_in(&rows) {
            Some(row) => page
                .child(self.back_link(cx))
                .child(columns().mt(px(16.)).child(self.panel_column(row, cx))),
            None => page.child(head(cx)).child(columns().child(self.list_column(
                &rows,
                None,
                Look::Alone,
                cx,
            ))),
        }
    }
}

fn columns() -> Div {
    div().flex().flex_1().min_h_0().mt(px(23.)).gap(px(28.))
}

fn in_the_list_column(content: Div) -> Div {
    div()
        .mt(px(23.))
        .w_full()
        .max_w(px(LIST_WIDTH))
        .child(content)
}

fn head(cx: &App) -> Div {
    let palette = cx.palette();
    div()
        .flex()
        .flex_col()
        .flex_none()
        .gap(px(9.))
        .child(
            div()
                .text_role(TextRole::Title, cx)
                .text_color(hsla(palette.text))
                .child(labels::TITLE),
        )
        .child(
            div()
                .text_role(TextRole::Body, cx)
                .text_color(hsla(palette.muted))
                .child(labels::WHAT_IT_IS),
        )
}

fn column(id: &'static str, width: f32) -> Stateful<Div> {
    div()
        .id(id)
        .flex_basis(px(width))
        .flex_grow(1.)
        .flex_shrink(1.)
        .min_w_0()
        .h_full()
        .overflow_y_scroll()
        .pb(px(PADDING))
}

pub(super) fn error_text(text: String, cx: &App) -> Div {
    div()
        .text_role(TextRole::Detail, cx)
        .text_color(hsla(cx.palette().error))
        .child(text)
}

fn quiet_text(text: String, cx: &App) -> Div {
    div()
        .text_role(TextRole::Detail, cx)
        .text_color(hsla(cx.palette().muted))
        .child(text)
}

fn address(row: &RepoRow) -> String {
    let folder = row.folders.first().filter(|_| row.repo.has_no_name());
    match folder {
        Some(folder) => super::panel::shown_path(folder),
        None => tako_terminal::visible(&row.repo.0),
    }
}

impl ReposPage {
    fn list_column(
        &self,
        rows: &[RepoRow],
        shown: Option<&RepoRow>,
        look: Look,
        cx: &Context<ReposPage>,
    ) -> Stateful<Div> {
        column("repos-list", LIST_WIDTH)
            .when(rows.is_empty() && look == Look::BesideThePanel, |column| {
                column.max_w(px(LIST_WIDTH))
            })
            .child(self.controls(cx))
            .child(self.list(rows, shown, look, cx).mt(px(12.)))
            .children((!rows.is_empty()).then(|| self.under_the_list(rows.len(), cx)))
    }

    fn panel_column(&self, row: &RepoRow, cx: &Context<ReposPage>) -> Stateful<Div> {
        let selector = format!("panel-of-{}", row.repo);
        column("repo-panel", PANEL_WIDTH)
            .debug_selector(move || selector)
            .child(self.panel(row, cx))
    }

    fn back_link(&self, cx: &Context<ReposPage>) -> Div {
        let link = text_button(div().id("all-repos"), labels::ALL_REPOS, cx)
            .debug_selector(|| "all-repos".to_string())
            .flex()
            .items_center()
            .gap(px(4.))
            .text_role(TextRole::Body, cx)
            .text_color(hsla(cx.palette().tako_blue_text))
            .on_click(cx.listener(|page, _, _, cx| page.back_to_all_repos(cx)))
            .child(Icon::new(IconName::ChevronLeft).size(px(12.)))
            .child(labels::ALL_REPOS);
        div().flex().flex_none().child(link)
    }

    fn controls(&self, cx: &Context<ReposPage>) -> Div {
        let icon = Icon::new(IconName::Search)
            .size(px(12.))
            .text_color(hsla(cx.palette().muted));
        let input = Input::new(&self.search)
            .small()
            .prefix(icon)
            .cleanable(true)
            .text_role(TextRole::Detail, cx);
        let search = div()
            .debug_selector(|| "search-repos".to_string())
            .flex_1()
            .min_w_0()
            .child(Styled::h(input, px(FIELD_HEIGHT)));
        let sort = labels::sort_by(self.sort.label());
        let only = labels::only_with_the_dial(self.only);
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap_2()
            .child(search)
            .child(self.opens_a_menu(MenuOf::Sort, sort, true, cx))
            .child(self.opens_a_menu(MenuOf::Dial, only, true, cx))
    }

    fn list(
        &self,
        rows: &[RepoRow],
        shown: Option<&RepoRow>,
        look: Look,
        cx: &Context<ReposPage>,
    ) -> Div {
        if rows.is_empty() {
            return self.no_results(cx);
        }
        let palette = cx.palette();
        let last = rows.len() - 1;
        let rows = rows.iter().enumerate().map(|(place, row)| {
            let is_shown = shown.is_some_and(|shown| shown.repo == row.repo);
            repo_row(row, is_shown, look, cx)
                .when(place == 0, |row| row.rounded_t(px(9.)))
                .when(place == last, |row| row.rounded_b(px(9.)))
                .when(place != last, |row| {
                    row.border_b_1().border_color(hsla(palette.border))
                })
        });
        div()
            .flex()
            .flex_col()
            .rounded(px(10.))
            .border_1()
            .border_color(hsla(palette.border))
            .children(rows)
    }

    fn under_the_list(&self, shown: usize, cx: &Context<ReposPage>) -> Div {
        let total = self.repos(cx).len();
        let newest_first = self.sort == Sort::Recent;
        quiet_text(labels::under_the_list(shown, total, newest_first), cx)
            .debug_selector(|| "under-the-repos".to_string())
            .mt(px(18.))
    }
}

fn repo_row(row: &RepoRow, is_shown: bool, look: Look, cx: &Context<ReposPage>) -> Stateful<Div> {
    let palette = cx.palette();
    let fill = hsla(palette.fill);
    let RepoId(id) = row.repo.clone();
    let selector = format!("repo-{id}");
    let repo = row.repo.clone();
    is_a_stop_for_tab(div().id(selector.clone()))
        .debug_selector(move || selector)
        .flex()
        .flex_none()
        .items_center()
        .gap(px(12.))
        .h(px(ROW_HEIGHT))
        .px(px(16.))
        .cursor_pointer()
        .map(|row| match is_shown {
            true => row.bg(hsla(palette.ice)),
            false => row.hover(move |style| style.bg(fill)),
        })
        .focus_visible(move |style| style.bg(fill))
        .on_click(cx.listener(move |page, _, _, cx| page.pick(repo.clone(), cx)))
        .child(repo_badge(&id, BadgeSize::ExtraLarge, cx))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap(px(3.))
                .child(
                    div()
                        .truncate()
                        .text_role(TextRole::Label, cx)
                        .text_color(hsla(palette.text))
                        .child(row.name.clone()),
                )
                .child(
                    div()
                        .truncate()
                        .text_role(TextRole::Detail, cx)
                        .text_color(hsla(palette.muted))
                        .child(labels::under_a_repo(&address(row), row.folders.len())),
                ),
        )
        .children(row.dial.map(|dial| dial_pill(dial, cx)))
        .children((look == Look::Alone).then(|| {
            Icon::new(IconName::ChevronRight)
                .size(px(12.))
                .flex_none()
                .text_color(hsla(palette.faint))
        }))
}
