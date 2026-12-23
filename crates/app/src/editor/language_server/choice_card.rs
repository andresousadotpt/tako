use std::rc::Rc;

use gpui::prelude::FluentBuilder;
use gpui::{
    App, Context, Div, InteractiveElement, ParentElement, SharedString, StatefulInteractiveElement,
    Styled, div, px,
};
use gpui_component::scroll::ScrollableElement;
use tako_protocol::language_server::{ProgramFile, RunIn};
use tako_protocol::trust::LineChange;

use super::card::{Card, Placed};
use super::choice::{Choice, EVERY_ANSWER, is_new};
use super::labels::{self, About};
use crate::editor::view::EditorView;
use crate::parts::button::{ButtonKind, button};
use crate::parts::dialog::title_line;
use crate::parts::diff_line::diff_line;
use crate::parts::error_line::ASK_AN_AGENT;
use crate::parts::radio_list::{RadioRow, radio_list};
use crate::parts::raised::raised;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const WIDTH: f32 = 820.;
const FROM_THE_STATUS_LINE: f32 = 9.;
const FILE_LINE: f32 = 16.;
const LINE_GAP: f32 = 4.;
pub(super) const PADDING: f32 = 20.;

pub fn choice_card(
    card: &Card,
    changed_by: Option<&str>,
    ask_error: Option<SharedString>,
    cx: &Context<EditorView>,
) -> Placed {
    let palette = cx.palette();
    let choice = &card.choice;
    let language = choice.choices.language;
    let body = div()
        .flex()
        .flex_col()
        .gap(px(14.))
        .px(px(PADDING - 1.))
        .pt(px(PADDING - 2.))
        .child(title_line(cx).child(labels::when_may_it_run(language, &card.repo)))
        .child(labels::what_it_is(language))
        .child(question(About::WhereItRuns, choice, cx))
        .child(question(About::TheReposOwnCode, choice, cx))
        .children(program_files(choice, changed_by, cx))
        .children(choice.why_it_stays_off().map(|why| {
            div()
                .debug_selector(|| "why-it-stays-off".to_string())
                .text_role(TextRole::Detail, cx)
                .line_height(px(17.))
                .text_color(hsla(palette.soon))
                .child(why)
        }));
    let shown = raised(12., cx)
        .debug_selector(|| "language-server-choice".to_string())
        .text_role(TextRole::Body, cx)
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .overflow_y_scrollbar()
                .child(body),
        )
        .child(foot(card, ask_error, cx));
    Placed {
        card: shown,
        width: WIDTH,
        from_the_bottom: FROM_THE_STATUS_LINE,
    }
}

fn question(about: About, choice: &Choice, cx: &Context<EditorView>) -> Div {
    let (id, title, picked) = match about {
        About::WhereItRuns => ("where-it-runs", labels::WHERE_IT_RUNS, choice.run_in),
        About::TheReposOwnCode => ("repo-code", labels::THE_REPOS_OWN_CODE, choice.repo_code),
    };
    let rows = EVERY_ANSWER.map(|answer| {
        let label = labels::option_name(about, answer).into();
        match choice.why_you_cant_pick(about, answer) {
            Some(why) => RadioRow {
                label,
                detail: why.into(),
                is_picked: false,
                is_a_risk: false,
                can_pick: false,
            },
            None => RadioRow {
                label,
                detail: labels::option_detail(about, answer, &choice.choices).into(),
                is_picked: answer == picked,
                is_a_risk: about == About::TheReposOwnCode && answer == RunIn::Everywhere,
                can_pick: true,
            },
        }
    });
    let view = cx.weak_entity();
    let on_pick = Rc::new(move |place: usize, _: &mut gpui::Window, cx: &mut App| {
        let answer = EVERY_ANSWER[place];
        view.update(cx, |view, cx| {
            view.change_the_choice(
                |choice| match about {
                    About::WhereItRuns => choice.pick_where_it_runs(answer),
                    About::TheReposOwnCode => choice.pick_the_repos_code(answer),
                },
                cx,
            )
        })
        .ok();
    });
    div()
        .flex()
        .flex_col()
        .gap(px(12.))
        .child(
            div()
                .text_role(TextRole::Label, cx)
                .text_color(hsla(cx.palette().text))
                .child(title),
        )
        .child(radio_list(id, rows, on_pick, cx))
}

fn program_files(choice: &Choice, changed_by: Option<&str>, cx: &App) -> Option<Div> {
    let files = &choice.choices.program_files;
    if files.is_empty() {
        return None;
    }
    let sentence = labels::program_files(files.len(), choice.changed_files().len(), changed_by);
    Some(
        div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                div()
                    .debug_selector(|| "program-files".to_string())
                    .child(sentence),
            )
            .child(
                div()
                    .grid()
                    .grid_cols(2)
                    .gap(px(10.))
                    .children(files.iter().map(|file| file_box(file, cx))),
            ),
    )
}

fn file_box(file: &ProgramFile, cx: &App) -> Div {
    let palette = cx.palette();
    let path = file.path.display().to_string();
    let selector = format!("program-file-{path}");
    let is_new = is_new(file);
    let has_marks = !is_new && file.diff.iter().any(|line| line.change != LineChange::Same);
    let lines = file.diff.iter().map(|line| {
        let line = if is_new {
            &tako_protocol::trust::DiffLine {
                change: LineChange::Same,
                text: line.text.clone(),
            }
        } else {
            line
        };
        let is_plain = line.change == LineChange::Same;
        let shown = diff_line(line, has_marks, px(FILE_LINE), cx);
        if is_plain {
            shown.text_color(hsla(palette.text))
        } else {
            shown
        }
    });
    let known = file.repo_programs.iter().filter(|program| program.is_known);
    let warnings = file
        .problem
        .clone()
        .into_iter()
        .chain(known.map(|program| labels::runs_a_program(&program.name)));
    div()
        .debug_selector(move || selector)
        .flex()
        .flex_col()
        .min_w_0()
        .pt(px(8.))
        .pb(px(8.))
        .rounded(px(8.))
        .border_1()
        .border_color(hsla(palette.border))
        .bg(hsla(palette.subtle))
        .child(
            div()
                .px_3()
                .pb(px(3.))
                .text_role(TextRole::MonoSmall, cx)
                .line_height(px(FILE_LINE))
                .text_color(hsla(palette.muted))
                .child(path),
        )
        .children(lines)
        .children(warnings.map(|warning| {
            div()
                .debug_selector(|| "program-warning".to_string())
                .px_3()
                .pt(px(6.))
                .text_role(TextRole::Small, cx)
                .text_color(hsla(palette.soon))
                .child(warning)
        }))
}

fn foot(card: &Card, ask_error: Option<SharedString>, cx: &Context<EditorView>) -> Div {
    let palette = cx.palette();
    let has_failed = card.save_error.is_some();
    let ask_error = ask_error.filter(|_| has_failed);
    div()
        .flex()
        .flex_col()
        .flex_none()
        .px(px(PADDING - 1.))
        .pt(px(12.))
        .pb(px(16.))
        .text_role(TextRole::Detail, cx)
        .child(
            div()
                .flex()
                .items_center()
                .when(has_failed, |row| row.items_end())
                .justify_between()
                .gap(px(12.))
                .child(foot_text(card, cx))
                .child(foot_buttons(card, cx)),
        )
        .children(ask_error.map(|error| {
            div()
                .debug_selector(|| "choice-ask-error".to_string())
                .pt(px(LINE_GAP))
                .text_color(hsla(palette.error))
                .child(error)
        }))
}

fn foot_text(card: &Card, cx: &Context<EditorView>) -> Div {
    let palette = cx.palette();
    let text = div().min_w_0().text_color(hsla(palette.muted));
    let Some(why) = &card.save_error else {
        return text.child(labels::CHANGE_IT_LATER);
    };
    text.debug_selector(|| "choice-not-saved".to_string())
        .flex()
        .flex_col()
        .gap(px(LINE_GAP))
        .child(
            div()
                .text_color(hsla(palette.error))
                .child(labels::couldnt_save_your_choice(why)),
        )
        .child(labels::still_off(card.choice.choices.language))
}

fn foot_buttons(card: &Card, cx: &Context<EditorView>) -> Div {
    let has_failed = card.save_error.is_some();
    let save: SharedString = if has_failed {
        labels::TRY_AGAIN.into()
    } else if card.choice.starts_here() {
        labels::start(card.choice.choices.language).into()
    } else {
        labels::SAVE.into()
    };
    let secondary = ButtonKind::Secondary;
    let ask = has_failed.then(|| {
        button("ask-about-choice", ASK_AN_AGENT, secondary, cx)
            .debug_selector(|| "ask-about-choice".to_string())
            .on_click(cx.listener(|view, _, _, cx| view.ask_an_agent_about_the_choice(cx)))
    });
    let cancel = button("cancel-choice", crate::labels::CANCEL, secondary, cx)
        .debug_selector(|| "cancel-choice".to_string())
        .on_click(cx.listener(|view, _, window, cx| view.close_card(window, cx)));
    let save = button("save-choice", save, ButtonKind::Primary, cx)
        .debug_selector(|| "save-choice".to_string())
        .on_click(cx.listener(|view, _, window, cx| view.send_the_choice(window, cx)));
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(8.))
        .children(ask)
        .child(cancel)
        .child(save)
}
