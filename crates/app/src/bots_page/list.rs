use gpui::prelude::FluentBuilder;
use gpui::{
    App, Context, Div, ElementId, InteractiveElement, ParentElement, SharedString, Stateful,
    StatefulInteractiveElement, Styled, div, px,
};
use tako_protocol::bot::{Bot, BotContent, BotList, BotRunState, BotsToReview, Face};
use tako_protocol::storage::RepoId;

use super::line::{Line, Tone, line_of};
use super::{BotsPage, is_in, labels};
use crate::arms_page::not_trusted::ReviewTheRepo;
use crate::labels::REVIEW;
use crate::parts::button::{NamedButton, is_a_stop_for_tab};
use crate::parts::face::face;
use crate::parts::toggle::toggle;
use crate::pull_requests::draw::{note, other_button};
use crate::theme::palette::Color;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const FACE: f32 = 32.;
const SIDE: f32 = 13.;

pub(super) struct Group<'a> {
    pub repo: Option<&'a RepoId>,
    pub bots: Vec<&'a Bot>,
}

pub(super) fn groups(list: &BotList) -> Vec<Group<'_>> {
    let mut groups: Vec<Group> = Vec::new();
    for bot in &list.bots {
        let repo = bot.id.repo.as_ref();
        match groups.iter_mut().find(|group| group.repo == repo) {
            Some(group) => group.bots.push(bot),
            None => groups.push(Group {
                repo,
                bots: vec![bot],
            }),
        }
    }
    groups.sort_by_key(|group| group.repo.is_none());
    groups
}

impl BotsPage {
    pub(super) fn list(&self, list: &BotList, cx: &Context<BotsPage>) -> Stateful<Div> {
        let groups = groups(list).into_iter().map(|group| self.group(group, cx));
        let reviews = list.not_trusted.iter();
        let reviews = reviews.map(|repo| self.review_row(repo, cx));
        div()
            .id("bots-list")
            .debug_selector(|| "bots-list".to_string())
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .gap(px(12.))
            .px(px(SIDE))
            .pb(px(16.))
            .children(groups)
            .children(reviews)
    }

    fn group(&self, group: Group, cx: &Context<BotsPage>) -> Div {
        let title = match group.repo {
            Some(repo) => labels::in_a_repo(&self.name_of(repo, cx)),
            None => labels::YOURS.to_string(),
        };
        let rows = group.bots.into_iter().map(|bot| self.row(bot, cx));
        div()
            .flex()
            .flex_col()
            .child(
                div()
                    .px(px(8.))
                    .pb(px(5.))
                    .text_role(TextRole::Section, cx)
                    .text_color(hsla(cx.palette().muted))
                    .child(title),
            )
            .child(div().flex().flex_col().gap(px(2.)).children(rows))
    }

    fn row(&self, bot: &Bot, cx: &Context<BotsPage>) -> Stateful<Div> {
        let palette = cx.palette();
        let is_selected = self.selected.as_ref() == Some(&bot.id);
        let (fill, hover) = (hsla(palette.fill), hsla(palette.subtle));
        let id = bot.id.clone();
        let name = element_id("bot", bot);
        let selector = name.clone();
        let title = labels::title(&bot.id);
        let stays_gray = !bot.on && matches!(bot.content, BotContent::Fields(_));
        let color = if stays_gray {
            palette.muted
        } else {
            palette.text
        };
        let Line { text, tone } = line_of(bot, &self.now());
        let right = match (&bot.content, &bot.id.repo) {
            (BotContent::Fields(_), Some(_)) if !bot.on => Some(self.switch(bot, cx)),
            _ => self.when(bot).map(|when| {
                div()
                    .text_role(TextRole::Small, cx)
                    .text_color(hsla(palette.faint))
                    .child(when)
            }),
        };
        is_a_stop_for_tab(div().id(ElementId::Name(name)).button_named(title.clone()))
            .debug_selector(move || selector.to_string())
            .flex()
            .gap(px(10.))
            .items_center()
            .p(px(10.))
            .rounded(px(8.))
            .cursor_pointer()
            .map(|row| match is_selected {
                true => row.bg(fill),
                false => row.hover(move |style| style.bg(hover)),
            })
            .focus_visible(move |style| style.bg(fill))
            .on_click(cx.listener(move |page, _, _, cx| page.select(id.clone(), cx)))
            .child(face(&bot.id, face_of(bot), FACE, cx))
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
                            .text_color(hsla(color))
                            .child(title),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_role(TextRole::Detail, cx)
                            .text_color(hsla(color_of(tone, cx)))
                            .child(text),
                    ),
            )
            .children(right.map(|right| {
                div()
                    .flex()
                    .flex_none()
                    .h_full()
                    .when(bot.on, |right| right.items_start())
                    .when(!bot.on, |right| right.items_center())
                    .child(right)
            }))
    }

    fn when(&self, bot: &Bot) -> Option<String> {
        if bot.waits_in_line || is_in(bot, BotRunState::Working) {
            return Some("now".to_string());
        }
        let newest = bot.newest.as_ref()?;
        let at = newest.ended.as_ref().unwrap_or(&newest.started);
        Some(labels::when_in_the_list(at, &self.now()))
    }

    fn switch(&self, bot: &Bot, cx: &Context<BotsPage>) -> Div {
        let id = bot.id.clone();
        let selector = element_id("turn", bot);
        let switch = toggle(ElementId::Name(selector.clone()), bot.on, cx)
            .on_click(cx.listener(move |page, on: &bool, _, cx| page.turn(id.clone(), *on, cx)));
        div()
            .debug_selector(move || selector.to_string())
            .child(switch)
    }

    fn review_row(&self, repo: &BotsToReview, cx: &Context<BotsPage>) -> Div {
        let palette = cx.palette();
        let selector = format!("review-{}", repo.repo);
        let session = self
            .connection
            .read(cx)
            .session_in(&repo.folder)
            .map(|summary| summary.session.clone());
        let review = session.map(|session| {
            let asked = ReviewTheRepo {
                session,
                folder: repo.folder.clone(),
            };
            other_button("review-the-repo", REVIEW, cx)
                .on_click(cx.listener(move |_, _, _, cx| cx.emit(asked.clone())))
        });
        let name = self.name_of(&repo.repo, cx);
        div()
            .debug_selector(move || selector)
            .flex()
            .flex_none()
            .items_center()
            .justify_between()
            .gap(px(12.))
            .px(px(12.))
            .py(px(8.))
            .rounded(px(8.))
            .border_1()
            .border_color(hsla(palette.border))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .min_w_0()
                    .gap(px(3.))
                    .child(
                        div()
                            .text_role(TextRole::Button, cx)
                            .text_color(hsla(palette.text))
                            .child(labels::repo_has(&name, repo.count)),
                    )
                    .child(
                        note(labels::OFF_UNTIL_YOU_TRUST, palette.muted, cx)
                            .text_role(TextRole::Small, cx),
                    ),
            )
            .children(review)
    }
}

pub(super) fn face_of(bot: &Bot) -> &Face {
    match &bot.content {
        BotContent::Fields(fields) => &fields.face,
        BotContent::Error(_) => &Face::Initials,
    }
}

fn color_of(tone: Tone, cx: &App) -> Color {
    let palette = cx.palette();
    match tone {
        Tone::Plain => palette.muted,
        Tone::Working => palette.tako_blue_text,
        Tone::NeedsYou => palette.soon,
        Tone::Wrong => palette.error,
    }
}

fn element_id(what: &str, bot: &Bot) -> SharedString {
    let name = &bot.id.name;
    match &bot.id.repo {
        Some(repo) => format!("{what}-{repo}/{name}").into(),
        None => format!("{what}-{name}").into(),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::super::line::tests::bot;
    use super::*;

    #[test]
    fn repos_come_first_then_your_own_bots() {
        let of =
            |repo: Option<&str>, name: &str| bot(json!({ "id": { "repo": repo, "name": name } }));
        let list = BotList {
            bots: vec![
                of(None, "inbox"),
                of(Some("web"), "docs"),
                of(Some("api"), "fix-ci"),
                of(Some("web"), "bumps"),
            ],
            not_trusted: Vec::new(),
        };
        let shown: Vec<(Option<&str>, usize)> = groups(&list)
            .iter()
            .map(|group| {
                let repo = group.repo.map(|repo| repo.0.as_str());
                (repo, group.bots.len())
            })
            .collect();
        assert_eq!(shown, [(Some("web"), 2), (Some("api"), 1), (None, 1)]);
    }
}
