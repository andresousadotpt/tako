use gpui::prelude::FluentBuilder;
use gpui::{
    Anchor, AnyElement, App, Context, Div, Focusable, FontWeight, InteractiveElement, IntoElement,
    ParentElement, Render, Stateful, StatefulInteractiveElement, Styled, Window, div, px,
};
use gpui_component::Icon;
use gpui_component::input::{Escape, Input};
use gpui_kit_assets::IconName;
use tako_protocol::business_knowledge::KeepRuleResult;
use tako_protocol::storage::RepoId;

use super::{Card, KeepRule, Stage, Trouble, repos_that_keep_rules};
use crate::labels::keep_rule as labels;
use crate::parts::button::{ButtonKind, button, is_a_stop_for_tab};
use crate::parts::dropdown::dropdown;
use crate::parts::error_line::ASK_AN_AGENT;
use crate::parts::menu::{menu_box, opens_a_menu, under_the_control};
use crate::parts::repo_badge::{BadgeSize, name_of_repo, repo_badge};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const REPO_MENU_WIDTH: f32 = 190.;
const CHECK: f32 = 12.;

impl Render for KeepRule {
    fn render(&mut self, window: &mut Window, cx: &mut Context<KeepRule>) -> impl IntoElement {
        let shown = self.card.as_ref().map(|card| match &card.stage {
            Stage::Asks(trouble) => self.asks(card, trouble.as_ref(), window, cx),
            Stage::Saving => self.asks(card, None, window, cx),
            Stage::Kept { kept, not_undone } => {
                self.kept_line(card, kept, not_undone.as_deref(), cx)
            }
        });
        div().children(shown)
    }
}

impl KeepRule {
    fn asks(
        &self,
        card: &Card,
        trouble: Option<&Trouble>,
        window: &Window,
        cx: &Context<KeepRule>,
    ) -> AnyElement {
        let palette = cx.palette();
        let heading = div()
            .text_role(TextRole::Small, cx)
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(hsla(palette.tako_blue_text))
            .child(labels::KEEP_THIS_RULE);
        let has_a_secret = trouble == Some(&Trouble::HasASecret);
        let border = if has_a_secret {
            palette.error_border
        } else if card.field.focus_handle(cx).is_focused(window) {
            palette.active
        } else {
            palette.border
        };
        let field = div()
            .debug_selector(|| "rule-to-keep".to_string())
            .flex()
            .items_center()
            .h(px(36.))
            .px(px(12.))
            .rounded(px(8.))
            .border_1()
            .border_color(hsla(border))
            .bg(hsla(palette.background))
            .child(
                Input::new(&card.field)
                    .appearance(false)
                    .p_0()
                    .text_role(TextRole::Body, cx),
            );
        let troubles = trouble
            .map(|trouble| trouble.text().to_string())
            .into_iter()
            .chain(card.ask_error.clone())
            .map(|text| {
                div()
                    .debug_selector(|| "rule-not-kept".to_string())
                    .text_role(TextRole::Detail, cx)
                    .text_color(hsla(palette.error))
                    .child(text)
            });
        div()
            .debug_selector(|| "keep-this-rule".to_string())
            .on_action(cx.listener(|keep, _: &Escape, _, cx| keep.go_away(cx)))
            .flex()
            .flex_col()
            .gap(px(8.))
            .px(px(16.))
            .pt(px(12.))
            .pb(px(15.))
            .rounded(px(12.))
            .border_1()
            .border_color(hsla(palette.ice_strong))
            .bg(hsla(palette.ice))
            .child(heading)
            .child(field)
            .children(troubles)
            .child(self.answers(card, trouble, cx))
            .into_any_element()
    }

    fn answers(&self, card: &Card, trouble: Option<&Trouble>, cx: &Context<KeepRule>) -> Div {
        let no = answer("dont-keep-the-rule", labels::NO, ButtonKind::Secondary, cx)
            .on_click(cx.listener(|keep, _, _, cx| keep.go_away(cx)));
        let row = div().flex().items_center().gap_2().mt(px(4.));
        if let Some(Trouble::CantSave(why)) = trouble {
            let why = why.clone();
            let again = answer("keep-the-rule", labels::TRY_AGAIN, ButtonKind::Primary, cx)
                .on_click(cx.listener(|keep, _, _, cx| keep.keep(cx)));
            let ask = answer(
                "ask-about-the-rule",
                ASK_AN_AGENT,
                ButtonKind::Secondary,
                cx,
            )
            .on_click(cx.listener(move |keep, _, _, cx| keep.ask_an_agent(why.clone(), cx)));
            return row.children([again, ask, no]);
        }
        let is_empty = card.field.read(cx).value().trim().is_empty();
        let is_saving = matches!(card.stage, Stage::Saving);
        let keep = if trouble.is_some() || is_empty || is_saving {
            answer("keep-the-rule", labels::KEEP_IT, ButtonKind::Disabled, cx)
        } else {
            answer("keep-the-rule", labels::KEEP_IT, ButtonKind::Primary, cx)
                .on_click(cx.listener(|keep, _, _, cx| keep.keep(cx)))
        };
        row.children([keep, no])
            .child(div().flex_1())
            .child(
                div()
                    .mr(px(2.))
                    .text_role(TextRole::Small, cx)
                    .text_color(hsla(cx.palette().muted))
                    .child(labels::IN),
            )
            .child(self.repo_picker(card, cx))
    }

    fn repo_picker(&self, card: &Card, cx: &Context<KeepRule>) -> Div {
        let shows = card.shows_the_repos;
        let value = div()
            .flex()
            .items_center()
            .gap_1p5()
            .child(repo_badge(&card.repo.0, BadgeSize::Medium, cx))
            .child(name_of_repo(&card.repo, cx));
        let control = dropdown("repo-of-the-rule", value, cx)
            .debug_selector(|| "repo-of-the-rule".to_string())
            .when(shows, |control| {
                control.border_color(hsla(cx.palette().active))
            });
        let control = opens_a_menu(
            control,
            shows,
            cx.listener(|keep, _, _, cx| keep.show_the_repos(true, cx)),
            cx.listener(|keep, _, _, cx| keep.show_the_repos(false, cx)),
        );
        div()
            .relative()
            .flex_none()
            .child(control)
            .children(shows.then(|| under_the_control(self.repo_menu(card, cx), Anchor::TopRight)))
    }

    fn repo_menu(&self, card: &Card, cx: &Context<KeepRule>) -> Stateful<Div> {
        let sessions = self.connection.read(cx).live_sessions();
        let repos = sessions
            .session(&card.session)
            .map(|live| repos_that_keep_rules(live.info()));
        let rows = repos.unwrap_or_default().into_iter().enumerate();
        menu_box("repos-to-keep-in", REPO_MENU_WIDTH, cx)
            .gap(px(1.))
            .on_mouse_down_out(cx.listener(|keep, _, _, cx| keep.show_the_repos(false, cx)))
            .on_action(cx.listener(|keep, _: &Escape, _, cx| keep.show_the_repos(false, cx)))
            .children(rows.map(|(place, repo)| {
                let is_picked = repo == card.repo;
                repo_row(place, &repo, is_picked, cx).on_click(
                    cx.listener(move |keep, _, _, cx| keep.pick_the_repo(repo.clone(), cx)),
                )
            }))
    }

    fn kept_line(
        &self,
        card: &Card,
        kept: &KeepRuleResult,
        not_undone: Option<&str>,
        cx: &Context<KeepRule>,
    ) -> AnyElement {
        let palette = cx.palette();
        let file = kept.file.clone();
        let open = answer(
            "open-the-rules",
            labels::OPEN_FILE,
            ButtonKind::Secondary,
            cx,
        )
        .on_click(cx.listener(move |keep, _, _, cx| keep.open_the_file(&file, cx)));
        let undo = answer(
            "take-back-the-rule",
            labels::UNDO,
            ButtonKind::Secondary,
            cx,
        )
        .on_click(cx.listener(|keep, _, _, cx| keep.undo(cx)));
        let said = div()
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .gap(px(8.))
            .child(
                Icon::new(IconName::Check)
                    .size(px(CHECK))
                    .text_color(hsla(palette.success)),
            )
            .child(
                div()
                    .text_role(TextRole::Label, cx)
                    .text_color(hsla(palette.text))
                    .child(labels::kept_for(&name_of_repo(&card.repo, cx))),
            );
        let line = div()
            .flex()
            .items_center()
            .gap_2()
            .child(said)
            .children([open, undo]);
        let why = not_undone.map(|why| {
            div()
                .debug_selector(|| "rule-not-kept".to_string())
                .text_role(TextRole::Detail, cx)
                .text_color(hsla(palette.error))
                .child(why.to_string())
        });
        div()
            .debug_selector(|| "rule-kept".to_string())
            .flex()
            .flex_col()
            .gap(px(6.))
            .pl(px(14.))
            .pr(px(11.))
            .py(px(8.5))
            .rounded(px(12.))
            .border_1()
            .border_color(hsla(palette.border))
            .bg(hsla(palette.background))
            .child(line)
            .children(why)
            .into_any_element()
    }
}

fn answer(id: &'static str, label: &'static str, kind: ButtonKind, cx: &App) -> Stateful<Div> {
    button(id, label, kind, cx).debug_selector(move || id.to_string())
}

fn repo_row(place: usize, repo: &RepoId, is_picked: bool, cx: &App) -> Stateful<Div> {
    let palette = cx.palette();
    let hover = hsla(palette.fill);
    let check = is_picked.then(|| {
        Icon::new(IconName::Check)
            .size(px(CHECK))
            .text_color(hsla(palette.tako_blue_text))
    });
    is_a_stop_for_tab(div().id(("repo-to-keep-in", place)))
        .debug_selector(move || format!("repo-to-keep-in-{place}"))
        .flex()
        .items_center()
        .gap_2()
        .h(px(28.))
        .px_2()
        .rounded(px(5.))
        .text_role(TextRole::Body, cx)
        .text_color(hsla(palette.text))
        .cursor_pointer()
        .when(is_picked, |row| row.bg(hover))
        .hover(move |style| style.bg(hover))
        .focus_visible(move |style| style.bg(hover))
        .child(repo_badge(&repo.0, BadgeSize::Medium, cx))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .child(name_of_repo(repo, cx)),
        )
        .children(check)
}
