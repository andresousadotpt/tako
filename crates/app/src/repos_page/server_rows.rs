use gpui::{
    AnyElement, Context, Div, InteractiveElement, IntoElement, KeyDownEvent, ParentElement,
    StatefulInteractiveElement, Styled, div, px,
};
use tako_protocol::language_server::{Language, ProgramFile, RunIn};
use tako_protocol::storage::RepoId;

use super::menus::MenuOf;
use super::panel::section;
use super::servers::Server;
use super::view::error_text;
use super::{ReposPage, labels};
use crate::editor::language_server::choice::Choice;
use crate::editor::language_server::choice_card::choice_card;
use crate::editor::language_server::form::ShowsAForm;
use crate::editor::language_server::labels::{About, WHERE_IT_RUNS, option_name, run_its_own_code};
use crate::parts::button::text_button;
use crate::parts::dialog::over_the_window;
use crate::settings_page::labels as settings_labels;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const NAME_WIDTH: f32 = 86.;
const QUESTION_WIDTH: f32 = 166.;
const ROW_HEIGHT: f32 = 28.;
const ROW_GAP: f32 = 7.;
const AROUND_THE_CARD: f32 = 24.;

impl ReposPage {
    pub(super) fn language_servers(&self, repo: &RepoId, cx: &Context<ReposPage>) -> Option<Div> {
        if !self.can_save(repo) {
            return None;
        }
        let mut servers = self.servers.of(repo).peekable();
        servers.peek()?;
        let rows = servers.map(|(language, server)| {
            let content = match server {
                Ok(server) => self.server(repo, language, server, cx),
                Err(why) => error_text(why.clone(), cx)
                    .debug_selector(|| "cant-read-language-server".to_string()),
            };
            div()
                .debug_selector(move || format!("language-server-{}", labels::language(language)))
                .flex()
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .items_center()
                        .w(px(NAME_WIDTH))
                        .h(px(ROW_HEIGHT))
                        .text_role(TextRole::Label, cx)
                        .text_color(hsla(cx.palette().text))
                        .child(labels::language(language)),
                )
                .child(content.flex_1().min_w_0())
        });
        Some(
            section(labels::LANGUAGE_SERVERS, cx)
                .mt(px(20.))
                .child(div().flex().flex_col().gap(px(ROW_GAP)).children(rows)),
        )
    }

    fn server(
        &self,
        repo: &RepoId,
        language: Language,
        server: &Server,
        cx: &Context<ReposPage>,
    ) -> Div {
        let choice = &server.choice;
        let runs = choice.run_in != RunIn::Off;
        let not_saved = self.servers.why_not_saved(repo, language).map(|why| {
            error_text(settings_labels::not_saved(why), cx)
                .debug_selector(|| "language-server-not-saved".to_string())
        });
        div()
            .flex()
            .flex_col()
            .gap(px(ROW_GAP))
            .child(self.question(repo, language, About::WhereItRuns, choice, cx))
            .children(runs.then(|| accepted_files(language, server, cx)).flatten())
            .children(runs.then(|| self.question(repo, language, About::ItsOwnCode, choice, cx)))
            .children(why_it_stays_off(choice).map(|why| {
                div()
                    .debug_selector(|| "why-the-server-stays-off".to_string())
                    .text_role(TextRole::Detail, cx)
                    .line_height(px(17.))
                    .text_color(hsla(cx.palette().soon))
                    .child(why)
            }))
            .children(not_saved)
    }

    fn question(
        &self,
        repo: &RepoId,
        language: Language,
        about: About,
        choice: &Choice,
        cx: &Context<ReposPage>,
    ) -> Div {
        let (title, picked) = match about {
            About::WhereItRuns => (WHERE_IT_RUNS.to_string(), choice.run_in),
            About::ItsOwnCode => (run_its_own_code(choice.own()), choice.repo_code),
        };
        let now = option_name(about, picked, choice.own());
        let can_open = !self.servers.is_saving(repo, language);
        div()
            .flex()
            .items_center()
            .min_h(px(ROW_HEIGHT))
            .child(
                div()
                    .flex_none()
                    .w(px(QUESTION_WIDTH))
                    .text_role(TextRole::Body, cx)
                    .text_color(hsla(cx.palette().text_soft))
                    .child(title),
            )
            .child(self.opens_a_menu(MenuOf::Server(language, about), now, can_open, cx))
    }

    pub(super) fn card_over_the_page(&self, cx: &Context<ReposPage>) -> Option<AnyElement> {
        let form = self.servers.form()?;
        let ask_error = self.why_you_cant_ask().map(Into::into);
        let placed = choice_card(form, None, ask_error, cx);
        let card = placed
            .card
            .track_focus(&form.focus)
            .on_key_down(cx.listener(|page, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    cx.stop_propagation();
                    page.close_the_form(window, cx);
                }
            }))
            .occlude()
            .flex_col()
            .min_h_0()
            .w(px(placed.width))
            .max_w_full()
            .text_color(hsla(cx.palette().text_soft));
        let around = div()
            .flex()
            .flex_col()
            .items_center()
            .min_h_0()
            .w_full()
            .p(px(AROUND_THE_CARD))
            .child(card);
        Some(over_the_window("language-server-scrim", around, cx).into_any_element())
    }
}

fn accepted_files(language: Language, server: &Server, cx: &Context<ReposPage>) -> Option<Div> {
    let files = server.choice.choices.program_files.len();
    let palette = cx.palette();
    let id = "show-program-files";
    let show = text_button(div().id((id, language as usize)), labels::SHOW, cx)
        .debug_selector(move || format!("{id}-{}", labels::language(language)))
        .flex_none()
        .text_role(TextRole::Button, cx)
        .text_color(hsla(palette.tako_blue_text))
        .on_click(cx.listener(move |page, _, window, cx| {
            page.show_the_program_files(language, window, cx);
        }))
        .child(labels::SHOW);
    (files > 0).then(|| {
        div()
            .flex()
            .items_center()
            .gap(px(9.))
            .text_role(TextRole::Detail, cx)
            .text_color(hsla(palette.muted))
            .child(labels::accepted_files(server.accepted_files, files))
            .child(show)
    })
}

fn why_it_stays_off(choice: &Choice) -> Option<String> {
    let why = choice.why_it_stays_off()?;
    if choice.repo_code != RunIn::Off {
        return Some(why);
    }
    let names_a_program =
        |file: &&ProgramFile| file.repo_programs.iter().any(|program| program.is_known);
    let choices = &choice.choices;
    let named = choices.program_files.iter().find(names_a_program);
    let file = named.or_else(|| choices.first_that_needs_repo_code())?;
    Some(labels::off_until_it_runs_the_repos_code(
        choices.language,
        &file.path,
        named.is_some(),
    ))
}
