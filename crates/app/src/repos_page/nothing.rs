use gpui::{
    App, Context, Div, InteractiveElement, ParentElement, Stateful, StatefulInteractiveElement,
    Styled, div, px,
};

use super::{ReposPage, StartASession, labels};
use crate::labels::NEW_SESSION;
use crate::parts::button::{ButtonKind, button};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const HEIGHT: f32 = 190.;

impl ReposPage {
    pub(super) fn no_repos_yet(&self, cx: &Context<ReposPage>) -> Div {
        let start = button("start-a-session", NEW_SESSION, ButtonKind::Primary, cx)
            .debug_selector(|| "start-a-session".to_string())
            .on_click(cx.listener(|_, _, _, cx| cx.emit(StartASession)));
        nothing_here(
            labels::NO_REPOS_YET.to_string(),
            labels::HOW_A_REPO_GETS_HERE.to_string(),
            start,
            cx,
        )
        .debug_selector(|| "no-repos-yet".to_string())
    }

    pub(super) fn no_results(&self, cx: &Context<ReposPage>) -> Div {
        let query = self.query(cx);
        let hidden = self.rows_with(None, cx).len();
        let shown = match self.only {
            Some(dial) if hidden > 0 => {
                let clear = button(
                    "clear-the-filter",
                    labels::CLEAR_FILTER,
                    ButtonKind::Secondary,
                    cx,
                )
                .debug_selector(|| "clear-the-filter".to_string())
                .on_click(cx.listener(|page, _, _, cx| page.clear_the_filter(cx)));
                nothing_here(
                    labels::no_repo_with_the_dial(dial, &query),
                    labels::without_the_filter(hidden),
                    clear,
                    cx,
                )
            }
            _ => {
                let clear = button(
                    "clear-the-search",
                    labels::CLEAR_SEARCH,
                    ButtonKind::Secondary,
                    cx,
                )
                .debug_selector(|| "clear-the-search".to_string())
                .on_click(cx.listener(|page, _, window, cx| page.clear_the_search(window, cx)));
                nothing_here(
                    labels::no_repo_matches(&query),
                    labels::CHECK_THE_SPELLING.to_string(),
                    clear,
                    cx,
                )
            }
        };
        shown.debug_selector(|| "no-repo-matches".to_string())
    }
}

fn nothing_here(title: String, text: String, way_out: Stateful<Div>, cx: &App) -> Div {
    let palette = cx.palette();
    div()
        .flex()
        .flex_col()
        .flex_none()
        .items_center()
        .justify_center()
        .min_h(px(HEIGHT))
        .p_4()
        .rounded(px(10.))
        .border_1()
        .border_color(hsla(palette.border))
        .text_center()
        .child(
            div()
                .max_w_full()
                .text_role(TextRole::Label, cx)
                .text_color(hsla(palette.text))
                .child(title),
        )
        .child(
            div()
                .mt(px(5.))
                .text_role(TextRole::Detail, cx)
                .text_color(hsla(palette.muted))
                .child(text),
        )
        .child(way_out.mt(px(14.)))
}
