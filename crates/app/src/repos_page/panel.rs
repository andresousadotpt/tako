use std::env;
use std::path::Path;

use gpui::{
    App, Context, Div, InteractiveElement, ParentElement, StatefulInteractiveElement, Styled, div,
    px,
};
use gpui_component::Icon;
use gpui_kit_assets::IconName;
use tako_protocol::business_knowledge::KeptRules;
use tako_protocol::storage::{FileError, RepoId};
use tako_terminal::visible;

use super::list::RepoRow;
use super::menus::MenuOf;
use super::own::Kind;
use super::view::error_text;
use super::{ReposPage, labels};
use crate::arms_page::default_loop::{label_of, loops_to_pick};
use crate::labels::{home_path, practice as file_labels};
use crate::parts::button::text_button;
use crate::parts::repo_badge::{BadgeSize, repo_badge};
use crate::settings_page::labels as settings_labels;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const SIDE: f32 = 22.;
const PIN: f32 = 12.;

pub(super) fn shown_path(path: &Path) -> String {
    visible(&home_path(path, env::home_dir().as_deref()))
}

impl ReposPage {
    pub(super) fn panel(&self, row: &RepoRow, cx: &Context<ReposPage>) -> Div {
        let palette = cx.palette();
        let own = self.own.as_ref().and_then(|own| own.of(&row.repo));
        let broken = own.and_then(|own| own.error.as_ref());
        div()
            .flex()
            .flex_col()
            .p(px(SIDE))
            .rounded(px(14.))
            .border_1()
            .border_color(hsla(palette.border))
            .child(header(row, cx))
            .children(broken.map(|error| broken_file(error, cx).mt(px(16.))))
            .child(self.learning(&row.repo, cx).mt(px(18.)))
            .child(self.default_loop(&row.repo, cx).mt(px(20.)))
            .child(
                div()
                    .flex_none()
                    .h(px(1.))
                    .my(px(19.))
                    .bg(hsla(palette.border)),
            )
            .child(folders(row, cx))
            .children(self.business_knowledge(&row.repo, cx))
    }

    fn learning(&self, repo: &RepoId, cx: &Context<ReposPage>) -> Div {
        let text = self.dial_of(repo, cx).and_then(labels::what_the_dial_does);
        let text = text.map(|text| {
            div()
                .debug_selector(|| "what-the-dial-does".to_string())
                .text_role(TextRole::Detail, cx)
                .text_color(hsla(cx.palette().muted))
                .child(text)
        });
        section(labels::LEARNING, cx)
            .child(self.dial_control(repo, cx))
            .children(text)
            .children(self.trouble(repo, Kind::Dial, cx))
    }

    fn default_loop(&self, repo: &RepoId, cx: &Context<ReposPage>) -> Div {
        let details = self.details_of(repo);
        let loops = details.and_then(|details| details.loops.as_deref());
        let folder = details.map(|details| details.folder.as_path());
        let choices = loops_to_pick(loops.unwrap_or_default(), folder);
        let now = label_of(&self.loop_of(repo, cx), &choices);
        let yours = label_of(&self.your_loop(cx), &choices);
        let can_open = self.can_save(repo) && loops.is_some();
        section(labels::DEFAULT_LOOP, cx)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(self.opens_a_menu(MenuOf::Loop, now, can_open, cx))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_role(TextRole::Detail, cx)
                            .text_color(hsla(cx.palette().muted))
                            .child(labels::when_the_loop_runs(&yours)),
                    ),
            )
            .children(self.trouble(repo, Kind::Loop, cx))
    }

    fn trouble(&self, repo: &RepoId, kind: Kind, cx: &App) -> Option<Div> {
        let not_saved = self.not_saved.get(&(repo.clone(), kind));
        if let Some(why) = not_saved {
            let text = settings_labels::not_saved(why);
            return Some(
                error_text(text, cx).debug_selector(|| "repo-setting-not-saved".to_string()),
            );
        }
        let value = self.unreadable(repo, kind)?;
        Some(
            div()
                .debug_selector(|| "cant-read-repo-setting".to_string())
                .text_role(TextRole::Detail, cx)
                .text_color(hsla(cx.palette().soon))
                .child(settings_labels::cant_read(&value)),
        )
    }

    fn business_knowledge(&self, repo: &RepoId, cx: &App) -> Option<Div> {
        let shown = match &self.details_of(repo)?.rules {
            Ok(kept) => rules(kept, cx),
            Err(why) => error_text(why.clone(), cx)
                .debug_selector(|| "cant-read-business-knowledge".to_string()),
        };
        Some(
            section(labels::BUSINESS_KNOWLEDGE, cx)
                .mt(px(20.))
                .child(shown),
        )
    }
}

fn header(row: &RepoRow, cx: &App) -> Div {
    let palette = cx.palette();
    let address = (!row.repo.has_no_name()).then(|| {
        div()
            .truncate()
            .text_role(TextRole::MonoSmall, cx)
            .text_color(hsla(palette.muted))
            .child(visible(&row.repo.0))
    });
    div()
        .flex()
        .items_center()
        .gap(px(12.))
        .child(repo_badge(&row.repo.0, BadgeSize::Largest, cx))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap(px(4.))
                .child(
                    div()
                        .truncate()
                        .text_role(TextRole::SectionTitle, cx)
                        .text_color(hsla(palette.text))
                        .child(row.name.clone()),
                )
                .children(address),
        )
}

fn section(title: &'static str, cx: &App) -> Div {
    div().flex().flex_col().gap(px(8.)).child(
        div()
            .text_role(TextRole::Section, cx)
            .text_color(hsla(cx.palette().muted))
            .child(title),
    )
}

fn broken_file(error: &FileError, cx: &App) -> Div {
    let palette = cx.palette();
    let name = error.path.file_name().unwrap_or_default();
    let name = visible(&name.to_string_lossy());
    let path = error.path.clone();
    let open = text_button(div().id("open-repo-settings"), cx)
        .debug_selector(|| "open-repo-settings".to_string())
        .flex_none()
        .text_role(TextRole::Button, cx)
        .text_color(hsla(palette.tako_blue_text))
        .on_click(move |_, _, cx| cx.open_with_system(&path))
        .child(file_labels::OPEN_THE_FILE);
    let why = file_labels::cant_read(&name, error.line, &visible(&error.message));
    div()
        .debug_selector(|| "repo-settings-broken".to_string())
        .flex()
        .items_center()
        .gap(px(12.))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_role(TextRole::Detail, cx)
                .text_color(hsla(palette.soon))
                .child(why),
        )
        .child(open)
}

fn folders(row: &RepoRow, cx: &App) -> Div {
    let palette = cx.palette();
    let has_a_remote = !row.repo.has_no_name();
    let folders = row.folders.iter().enumerate().map(|(place, folder)| {
        let same = (place > 0 && has_a_remote).then(|| {
            div()
                .debug_selector(|| "same-remote".to_string())
                .flex_none()
                .text_role(TextRole::Small, cx)
                .text_color(hsla(palette.muted))
                .child(labels::SAME_REMOTE)
        });
        div()
            .flex()
            .items_center()
            .gap(px(9.))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_role(TextRole::Mono, cx)
                    .text_color(hsla(palette.text))
                    .child(shown_path(folder)),
            )
            .children(same)
    });
    section(labels::FOLDERS, cx).child(div().flex().flex_col().gap(px(6.)).children(folders))
}

fn rules(kept: &KeptRules, cx: &App) -> Div {
    let palette = cx.palette();
    let head = div()
        .flex()
        .items_center()
        .justify_between()
        .gap(px(12.))
        .h(px(30.))
        .px(px(12.))
        .rounded_t(px(9.))
        .bg(hsla(palette.subtle))
        .text_color(hsla(palette.muted))
        .child(
            div()
                .min_w_0()
                .truncate()
                .text_role(TextRole::MonoSmall, cx)
                .text_color(hsla(palette.label))
                .child(shown_path(&kept.file)),
        )
        .child(
            div()
                .flex_none()
                .text_role(TextRole::Small, cx)
                .child(labels::NEVER_COMMITTED),
        );
    let rules = kept.rules.iter().enumerate().map(|(place, rule)| {
        let pin = Icon::new(IconName::Pin)
            .size(px(PIN))
            .flex_none()
            .mt(px(2.))
            .text_color(hsla(palette.muted));
        div()
            .debug_selector(move || format!("kept-rule-{place}"))
            .flex()
            .items_start()
            .gap(px(7.))
            .px(px(12.))
            .py(px(10.))
            .child(pin)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_role(TextRole::Body, cx)
                    .text_color(hsla(palette.text))
                    .child(visible(rule)),
            )
    });
    div()
        .debug_selector(|| "business-knowledge".to_string())
        .flex()
        .flex_col()
        .rounded(px(10.))
        .border_1()
        .border_color(hsla(palette.border))
        .child(head)
        .children(rules)
}
