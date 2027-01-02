use std::rc::Rc;

use gpui::prelude::FluentBuilder;
use gpui::{
    App, Context, Div, InteractiveElement, ParentElement, SharedString, StatefulInteractiveElement,
    Styled, div, px,
};
use gpui_component::scroll::ScrollableElement;
use tako_protocol::language_server::ProgramFile;
use tako_protocol::trust::LineChange;

use super::card::Placed;
use super::choice::{Choice, is_new};
use super::failed_save::{ask_about_failed_save, cant_ask, failed_save_text};
use super::form::{Form, ShowsAForm};
use super::labels::{self, About};
use crate::parts::button::{ButtonKind, button};
use crate::parts::dialog::title_line;
use crate::parts::diff_line::diff_line;
use crate::parts::radio_list::{RadioRow, RowStyle, radio_list};
use crate::parts::raised::raised;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};
use tako_protocol::repo_or_folder::RepoOrFolder;

const WIDTH: f32 = 820.;
pub(super) const FROM_THE_STATUS_LINE: f32 = 9.;
const FILE_LINE: f32 = 16.;
pub(super) const BODY_LINE: f32 = 16.;
pub(super) const INTRO_LINE: f32 = 20.;
pub(super) const PADDING: f32 = 20.;

pub fn choice_card<V: ShowsAForm>(
    form: &Form,
    changed_by: Option<&str>,
    ask_error: Option<SharedString>,
    cx: &Context<V>,
) -> Placed {
    let choice = &form.choice;
    let language = choice.choices.language;
    let body = div()
        .flex()
        .flex_col()
        .gap(px(14.))
        .px(px(PADDING - 1.))
        .pt(px(PADDING - 2.))
        .child(title_line(cx).child(form.title()))
        .child(
            div()
                .my(px(-(INTRO_LINE - BODY_LINE) / 2.))
                .line_height(px(INTRO_LINE))
                .children(labels::what_it_is(language, choice.own())),
        )
        .child(question(About::WhereItRuns, choice, cx))
        .child(question(About::ItsOwnCode, choice, cx))
        .children(program_files(choice, changed_by, cx))
        .children(why_it_stays_off(choice, cx));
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
        .child(foot(form, ask_error, cx));
    Placed {
        card: shown,
        width: WIDTH,
        from_the_bottom: FROM_THE_STATUS_LINE,
    }
}

fn question<V: ShowsAForm>(about: About, choice: &Choice, cx: &Context<V>) -> Div {
    let (id, title, picked) = match about {
        About::WhereItRuns => (
            "where-it-runs",
            labels::WHERE_IT_RUNS.to_string(),
            choice.run_in,
        ),
        About::ItsOwnCode => (
            "repo-code",
            labels::run_its_own_code(choice.own()),
            choice.repo_code,
        ),
    };
    let answers = choice.answers_to_pick();
    let rows: Vec<RadioRow> = answers
        .iter()
        .map(|&answer| {
            let label = labels::option_name(about, answer, choice.own()).into();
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
                    is_a_risk: choice.runs_an_arms_code(about, answer),
                    can_pick: true,
                },
            }
        })
        .collect();
    let view = cx.weak_entity();
    let on_pick = Rc::new(move |place: usize, _: &mut gpui::Window, cx: &mut App| {
        let answer = answers[place];
        view.update(cx, |view, cx| {
            view.change_the_choice(
                |choice| match about {
                    About::WhereItRuns => choice.pick_where_it_runs(answer),
                    About::ItsOwnCode => choice.pick_the_repos_code(answer),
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
        .child(radio_list(id, RowStyle::Plain, rows, on_pick, cx))
}

pub(super) fn why_it_stays_off(choice: &Choice, cx: &App) -> Option<Div> {
    let why = choice.why_it_stays_off()?;
    Some(
        div()
            .debug_selector(|| "why-it-stays-off".to_string())
            .text_role(TextRole::Detail, cx)
            .line_height(px(17.))
            .text_color(hsla(cx.palette().soon))
            .child(why),
    )
}

pub(super) fn program_files(choice: &Choice, changed_by: Option<&str>, cx: &App) -> Option<Div> {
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
                    .children(files.iter().map(|file| file_box(file, choice.own(), cx))),
            ),
    )
}

fn file_box(file: &ProgramFile, own: RepoOrFolder, cx: &App) -> Div {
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
    let programs = file.repo_programs.iter().map(|program| {
        if program.is_known {
            labels::runs_a_program(&program.name, own)
        } else {
            labels::cant_tell_what_runs(&program.name, own)
        }
    });
    let warnings = file.problem.clone().into_iter().chain(programs);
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

fn foot<V: ShowsAForm>(form: &Form, ask_error: Option<SharedString>, cx: &Context<V>) -> Div {
    let has_failed = form.has_failed_save();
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
                .child(foot_text(form, cx))
                .child(foot_buttons(form, cx)),
        )
        .children(ask_error.map(|error| cant_ask(error, cx)))
}

fn foot_text(form: &Form, cx: &App) -> Div {
    let palette = cx.palette();
    if let Some(why) = form.why_not_saved() {
        let language = form.choice.choices.language;
        return failed_save_text(
            why,
            labels::what_a_failed_save_keeps(language, form.choice.here),
            cx,
        );
    }
    let line = div().min_w_0();
    let kept = form.keeps_answers.then_some(&form.choice);
    match kept.and_then(Choice::why_not_saved_yet) {
        Some(why) => line
            .debug_selector(|| "answers-not-saved-yet".to_string())
            .text_color(hsla(palette.soon))
            .child(why),
        None => line
            .text_color(hsla(palette.muted))
            .child(labels::change_it_later(form.choice.own())),
    }
}

fn foot_buttons<V: ShowsAForm>(form: &Form, cx: &Context<V>) -> Div {
    let has_failed = form.has_failed_save();
    let save: SharedString = if has_failed {
        labels::TRY_AGAIN.into()
    } else if form.choice.starts_here() {
        labels::start(form.choice.choices.language).into()
    } else {
        labels::SAVE.into()
    };
    let secondary = ButtonKind::Secondary;
    let cancel = button("cancel-choice", crate::labels::CANCEL, secondary, cx)
        .debug_selector(|| "cancel-choice".to_string())
        .on_click(cx.listener(|view, _, window, cx| view.close_the_form(window, cx)));
    let save = button("save-choice", save, ButtonKind::Primary, cx)
        .debug_selector(|| "save-choice".to_string())
        .on_click(cx.listener(|view, _, window, cx| view.send_the_choice(window, cx)));
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(8.))
        .children(has_failed.then(|| ask_about_failed_save(cx)))
        .child(cancel)
        .child(save)
}
