use gpui::prelude::FluentBuilder;
use gpui::{
    App, Context, Div, InteractiveElement, ParentElement, StatefulInteractiveElement, Styled, div,
    px,
};
use tako_protocol::repo_settings::LearningDial;
use tako_protocol::storage::RepoId;

use super::menus::EVERY_DIAL;
use super::{ReposPage, labels};
use crate::parts::button::text_button;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const HEIGHT: f32 = 36.;

pub fn dial_pill(dial: LearningDial, cx: &App) -> Div {
    let palette = cx.palette();
    let pill = div()
        .flex()
        .flex_none()
        .items_center()
        .h(px(20.))
        .px_2()
        .rounded_full()
        .border_1()
        .text_role(TextRole::Detail, cx)
        .child(labels::dial(dial));
    match dial {
        LearningDial::Learn => pill
            .border_color(hsla(palette.ice_strong))
            .bg(hsla(palette.ice_strong))
            .text_color(hsla(palette.tako_blue_text)),
        LearningDial::Balanced => pill
            .border_color(hsla(palette.border))
            .bg(hsla(palette.background))
            .text_color(hsla(palette.text_soft)),
        LearningDial::Ship => pill
            .border_color(hsla(palette.fill))
            .bg(hsla(palette.fill))
            .text_color(hsla(palette.label)),
    }
}

impl ReposPage {
    pub(super) fn dial_control(&self, repo: &RepoId, cx: &Context<ReposPage>) -> Div {
        let palette = cx.palette();
        let now = self.readable_dial_of(repo, cx);
        let can_save = self.can_save(repo);
        let choices = EVERY_DIAL.map(|dial| {
            let is_picked = now == Some(dial);
            let (role, color) = match (can_save, is_picked) {
                (false, _) => (TextRole::Body, palette.faint),
                (true, true) => (TextRole::Label, palette.text),
                (true, false) => (TextRole::Body, palette.muted),
            };
            let id = match dial {
                LearningDial::Learn => "dial-learn",
                LearningDial::Balanced => "dial-balanced",
                LearningDial::Ship => "dial-ship",
            };
            let choice = if can_save {
                let repo = repo.clone();
                text_button(div().id(id), labels::dial(dial), cx).on_click(
                    cx.listener(move |page, _, _, cx| page.set_the_dial(repo.clone(), dial, cx)),
                )
            } else {
                div().id(id)
            };
            choice
                .debug_selector(move || {
                    let picked = if is_picked { "-picked" } else { "" };
                    format!("{id}{picked}")
                })
                .flex()
                .flex_1()
                .items_center()
                .justify_center()
                .rounded(px(6.))
                .text_role(role, cx)
                .text_color(hsla(color))
                .when(is_picked, |choice| {
                    choice.bg(hsla(palette.background)).shadow_sm()
                })
                .child(labels::dial(dial))
        });
        div()
            .debug_selector(|| "learning-dial".to_string())
            .flex()
            .h(px(HEIGHT))
            .p(px(3.))
            .rounded(px(8.))
            .bg(hsla(palette.fill))
            .children(choices)
    }
}
