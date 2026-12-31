use gpui::prelude::FluentBuilder;
use gpui::{
    Context, Div, InteractiveElement, ParentElement, SharedString, StatefulInteractiveElement,
    Styled, div, px,
};
use gpui_component::scroll::ScrollableElement;

use super::card::Placed;
use super::choice::Answers;
use super::choice_card::{
    BODY_LINE, FROM_THE_STATUS_LINE, INTRO_LINE, PADDING, program_files, why_it_stays_off,
};
use super::failed_save::{ask_about_failed_save, cant_ask, failed_save_text};
use super::form::{Form, ShowsAForm};
use super::labels;
use crate::editor::view::EditorView;
use crate::parts::button::{ButtonKind, button};
use crate::parts::dialog::title_line;
use crate::parts::raised::raised;
use crate::theme::type_scale::{TextRole, TextRoleExt};

const WIDTH: f32 = 600.;

pub fn scratch_card(
    form: &Form,
    changed_by: Option<&str>,
    ask_error: Option<SharedString>,
    cx: &Context<EditorView>,
) -> Placed {
    let choice = &form.choice;
    let language = choice.choices.language;
    let body = div()
        .flex()
        .flex_col()
        .gap(px(14.))
        .px(px(PADDING - 1.))
        .pt(px(PADDING - 2.))
        .child(title_line(cx).child(labels::start_in_scratch_folders(language)))
        .child(
            div()
                .my(px(-(INTRO_LINE - BODY_LINE) / 2.))
                .line_height(px(INTRO_LINE))
                .children(labels::what_your_answer_does_in_scratch_folders(language)),
        )
        .children(program_files(choice, changed_by, cx))
        .children(why_it_stays_off(choice, cx));
    let shown = raised(12., cx)
        .debug_selector(|| "scratch-folders-choice".to_string())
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

fn foot(form: &Form, ask_error: Option<SharedString>, cx: &Context<EditorView>) -> Div {
    let language = form.choice.choices.language;
    let failed = form
        .why_not_saved()
        .map(|why| failed_save_text(why, labels::still_off_but_you_can_edit(language), cx));
    div()
        .flex()
        .flex_col()
        .flex_none()
        .gap(px(14.))
        .px(px(PADDING - 1.))
        .pt(px(15.))
        .pb(px(17.))
        .text_role(TextRole::Detail, cx)
        .children(failed)
        .child(buttons(form, cx))
        .children(ask_error.map(|error| cant_ask(error, cx)))
}

fn buttons(form: &Form, cx: &Context<EditorView>) -> Div {
    let choice = &form.choice;
    let start: SharedString = if choice.starts_here() {
        labels::start(choice.choices.language).into()
    } else {
        labels::SAVE.into()
    };
    let keep_it_off = button(
        "keep-it-off",
        labels::KEEP_IT_OFF,
        ButtonKind::Secondary,
        cx,
    )
    .debug_selector(|| "keep-it-off".to_string())
    .on_click(cx.listener(|view, _, window, cx| view.send_answers(Answers::OFF, window, cx)));
    let start = button("start-in-scratch-folders", start, ButtonKind::Primary, cx)
        .debug_selector(|| "start-in-scratch-folders".to_string())
        .on_click(cx.listener(|view, _, window, cx| view.send_the_choice(window, cx)));
    div()
        .flex()
        .justify_end()
        .gap(px(8.))
        .when(form.has_failed_save(), |row| {
            row.child(ask_about_failed_save(cx))
        })
        .child(keep_it_off)
        .child(start)
}
