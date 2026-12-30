use std::collections::BTreeMap;

use gpui::{
    Anchor, Context, Div, InteractiveElement, ParentElement, SharedString, Stateful,
    StatefulInteractiveElement, Styled, div, px,
};
use tako_protocol::storage::RepoId;
use tako_terminal::visible;

use super::{PracticePage, Show};
use crate::labels::practice as labels;
use crate::parts::button::text_button;
use crate::parts::dropdown::CHEVRON;
use crate::parts::menu::{menu_box, opens_a_menu, under_the_control};
use crate::parts::repo_badge::{BadgeSize, badge_unless_scratch, name_of_repo};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const MENU_WIDTH: f32 = 190.;

impl PracticePage {
    pub(super) fn filter(&self, cx: &Context<PracticePage>) -> Div {
        let palette = cx.palette();
        let hover = hsla(palette.fill);
        let name = match &self.show {
            Show::AllRepos => labels::ALL_REPOS.to_string(),
            Show::Only(repo) => name_of(repo.as_ref(), cx),
        };
        let open = cx.listener(|page, _, _, cx| page.show_the_filter(cx));
        let close = cx.listener(|page, _, _, cx| page.close_popovers(cx));
        let button = text_button(div().id("practice-filter"), cx)
            .debug_selector(|| "practice-filter".to_string())
            .flex()
            .items_center()
            .gap(px(5.))
            .h(px(28.))
            .px(px(12.))
            .rounded(px(6.))
            .border_1()
            .border_color(hsla(palette.border_strong))
            .bg(hsla(palette.background))
            .hover(move |style| style.bg(hover))
            .text_role(TextRole::Detail, cx)
            .text_color(hsla(palette.text))
            .child(name)
            .child(CHEVRON);
        let button = opens_a_menu(button, self.filter_is_open, open, close);
        let menu = self
            .filter_is_open
            .then(|| under_the_control(self.repos_menu(cx), Anchor::TopRight));
        div().relative().flex_none().child(button).children(menu)
    }

    fn repos_menu(&self, cx: &Context<PracticePage>) -> Stateful<Div> {
        let open = self.cards.iter().filter(|card| card.is_open());
        let mut counts: BTreeMap<Option<RepoId>, usize> = BTreeMap::new();
        for card in open {
            *counts.entry(card.item.item.repo.clone()).or_default() += 1;
        }
        let all = counts.values().sum();
        let (no_repo, repos): (Vec<_>, Vec<_>) =
            counts.into_iter().partition(|(repo, _)| repo.is_none());
        let rows = repos.into_iter().chain(no_repo);
        let rows = rows.map(|(repo, count)| self.row(Show::Only(repo), count, cx));
        menu_box("practice-repos", MENU_WIDTH, cx)
            .on_mouse_down_out(cx.listener(|page, _, _, cx| page.close_popovers(cx)))
            .child(self.row(Show::AllRepos, all, cx))
            .children(rows)
    }

    fn row(&self, show: Show, count: usize, cx: &Context<PracticePage>) -> Stateful<Div> {
        let palette = cx.palette();
        let hover = hsla(palette.fill);
        let is_picked = self.show == show;
        let (name, badge) = match &show {
            Show::AllRepos => (labels::ALL_REPOS.to_string(), None),
            Show::Only(repo) => {
                let badge = repo.as_ref();
                let badge =
                    badge.and_then(|repo| badge_unless_scratch(&repo.0, BadgeSize::Medium, cx));
                (name_of(repo.as_ref(), cx), badge)
            }
        };
        let role = if is_picked {
            TextRole::Button
        } else {
            TextRole::Detail
        };
        let selector = format!("practice-show-{name}");
        text_button(div().id(SharedString::from(selector.clone())), cx)
            .debug_selector(move || selector)
            .flex()
            .items_center()
            .gap(px(6.))
            .h(px(30.))
            .px(px(8.))
            .rounded(px(6.))
            .hover(move |style| style.bg(hover))
            .text_role(role, cx)
            .text_color(hsla(palette.text))
            .on_click(cx.listener(move |page, _, _, cx| {
                page.show = show.clone();
                page.close_popovers(cx);
            }))
            .children(is_picked.then_some("✓"))
            .children(badge)
            .child(div().flex_1().min_w_0().truncate().child(name))
            .child(
                div()
                    .text_role(TextRole::Small, cx)
                    .text_color(hsla(palette.muted))
                    .child(count.to_string()),
            )
    }
}

fn name_of(repo: Option<&RepoId>, cx: &Context<PracticePage>) -> String {
    repo.map_or_else(
        || labels::NO_REPO.to_string(),
        |repo| visible(&name_of_repo(repo, cx)),
    )
}
