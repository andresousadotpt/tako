use std::env;
use std::path::Path;

use gpui::{
    App, Context, Div, ElementId, Hsla, InteractiveElement, ParentElement,
    StatefulInteractiveElement, Styled, div, px,
};
use gpui_component::Icon;
use gpui_kit_assets::IconName;
use tako_protocol::business_knowledge::KeptRules;
use tako_protocol::storage::RepoId;
use tako_terminal::visible;

use super::list::RepoRow;
use super::menus::MenuOf;
use super::own::Kind;
use super::trouble::Trouble;
use super::view::error_text;
use super::{ReposPage, Whose, labels};
use crate::arms_page::default_loop::{label_of, loops_to_pick};
use crate::labels::home_path;
use crate::parts::button::text_button;
use crate::parts::repo_badge::{BadgeSize, repo_badge};
use crate::settings_page::labels as settings_labels;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const SIDE: f32 = 22.;
const PIN: f32 = 12.;
const TITLE_LINE: f32 = 15.;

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
            .children(broken.map(|error| {
                let trouble = Trouble::cant_read(error).rows_cant_change();
                self.trouble_box(trouble, cx)
                    .debug_selector(|| "repo-settings-broken".to_string())
                    .mt(px(16.))
            }))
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
            .children(self.language_servers(&row.repo, cx))
            .children(self.business_knowledge(&row.repo, cx))
    }

    fn learning(&self, repo: &RepoId, cx: &Context<ReposPage>) -> Div {
        let dial = self.readable_dial_of(repo, cx);
        let text = dial.map(labels::what_the_dial_does).map(|text| {
            div()
                .debug_selector(|| "what-the-dial-does".to_string())
                .text_role(TextRole::Detail, cx)
                .text_color(self.quiet_color(repo, cx))
                .child(text)
        });
        let yours = labels::yours_is(labels::dial(self.your_dial(cx)));
        section_with(
            labels::LEARNING,
            self.quiet_color(repo, cx),
            self.whose_it_is(repo, Kind::Dial, Some(yours), cx),
            cx,
        )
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
        section_with(
            labels::DEFAULT_LOOP,
            self.quiet_color(repo, cx),
            self.whose_it_is(repo, Kind::Loop, None, cx),
            cx,
        )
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
                        .text_color(self.quiet_color(repo, cx))
                        .child(labels::when_the_loop_runs(&yours)),
                ),
        )
        .children(self.trouble(repo, Kind::Loop, cx))
    }

    fn quiet_color(&self, repo: &RepoId, cx: &App) -> Hsla {
        let palette = cx.palette();
        hsla(if self.can_save(repo) {
            palette.muted
        } else {
            palette.faint
        })
    }

    fn whose_it_is(
        &self,
        repo: &RepoId,
        kind: Kind,
        yours: Option<String>,
        cx: &Context<ReposPage>,
    ) -> Option<Div> {
        let quiet = |text: String| {
            div()
                .text_role(TextRole::Detail, cx)
                .text_color(hsla(cx.palette().muted))
                .child(text)
        };
        let id = match kind {
            Kind::Dial => "use-my-dial",
            Kind::Loop => "use-my-loop",
        };
        match self.whose(repo, kind)? {
            Whose::Yours => Some(
                quiet(labels::YOUR_DEFAULT.to_string())
                    .debug_selector(move || format!("{id}-already")),
            ),
            Whose::TheRepos => {
                let repo = repo.clone();
                let link = text_button(
                    div().id(ElementId::Name(id.into())),
                    labels::USE_MY_DEFAULT,
                    cx,
                )
                .debug_selector(move || id.to_string())
                .text_role(TextRole::Button, cx)
                .text_color(hsla(cx.palette().tako_blue_text))
                .on_click(cx.listener(move |page, _, _, cx| page.use_mine(repo.clone(), kind, cx)))
                .child(labels::USE_MY_DEFAULT);
                Some(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(12.))
                        .children(yours.map(quiet))
                        .child(link),
                )
            }
        }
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

    fn business_knowledge(&self, repo: &RepoId, cx: &Context<ReposPage>) -> Option<Div> {
        let shown = match &self.details_of(repo)?.rules {
            Ok(KeptRules {
                error: Some(error), ..
            }) => self
                .trouble_box(Trouble::cant_read(error).with_its_folder(), cx)
                .debug_selector(|| "cant-read-the-rules".to_string()),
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

pub(super) fn section(title: &'static str, cx: &App) -> Div {
    section_with(title, hsla(cx.palette().muted), None, cx)
}

fn section_with(title: &'static str, color: Hsla, at_the_right: Option<Div>, cx: &App) -> Div {
    let title = div()
        .text_role(TextRole::Section, cx)
        .text_color(color)
        .child(title);
    div().flex().flex_col().gap(px(8.)).child(
        div()
            .flex()
            .items_center()
            .justify_between()
            .min_h(px(TITLE_LINE))
            .gap(px(12.))
            .child(title)
            .children(at_the_right),
    )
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
    let none = kept.rules.is_empty().then(|| {
        div()
            .debug_selector(|| "no-rules-yet".to_string())
            .p(px(12.))
            .text_role(TextRole::Detail, cx)
            .text_color(hsla(palette.muted))
            .child(labels::NO_RULES_YET)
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
        .children(none)
}
