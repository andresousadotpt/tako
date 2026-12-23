use gpui::{
    Context, Div, InteractiveElement, ParentElement, StatefulInteractiveElement, Styled, div, px,
};
use gpui_component::scroll::ScrollableElement;
use tako_protocol::language_server::ProgramFile;
use tako_protocol::trust::LineChange;

use super::card::{Card, Placed};
use super::choice_card::PADDING;
use super::labels;
use crate::editor::view::EditorView;
use crate::parts::button::{ButtonKind, button};
use crate::parts::dialog::title_line;
use crate::parts::diff_line::diff_line;
use crate::parts::raised::raised;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const WIDTH: f32 = 600.;
const FROM_THE_STATUS_LINE: f32 = 35.;
const LINE: f32 = 19.;

pub fn review_card(
    card: &Card,
    changed: &ProgramFile,
    changed_by: Option<&str>,
    cx: &Context<EditorView>,
) -> Placed {
    let choice = &card.choice;
    let language = choice.choices.language;
    let body = div()
        .flex()
        .flex_col()
        .gap(px(12.))
        .px(px(PADDING - 1.))
        .pt(px(PADDING - 2.))
        .child(title_line(cx).child(labels::who_changed(&changed.path, changed_by)))
        .child(
            div()
                .line_height(px(LINE))
                .child(labels::why_it_stopped(language, choice.here)),
        )
        .child(changed_file(changed, cx))
        .child(
            div()
                .pt(px(2.))
                .text_role(TextRole::Detail, cx)
                .text_color(hsla(cx.palette().muted))
                .child(labels::not_now_keeps_it_off(language)),
        );
    let shown = raised(12., cx)
        .debug_selector(|| "program-file-review".to_string())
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
        .child(buttons(cx));
    Placed {
        card: shown,
        width: WIDTH,
        from_the_bottom: FROM_THE_STATUS_LINE,
    }
}

fn changed_file(file: &ProgramFile, cx: &Context<EditorView>) -> Div {
    let palette = cx.palette();
    let count = |change| {
        let lines = file.diff.iter().filter(|line| line.change == change);
        lines.count() as u32
    };
    let counts = format!(
        "{} {}",
        crate::labels::added_lines(count(LineChange::Added)),
        crate::labels::removed_lines(count(LineChange::Removed))
    );
    div()
        .flex()
        .flex_col()
        .flex_none()
        .overflow_hidden()
        .rounded(px(8.))
        .border_1()
        .border_color(hsla(palette.border))
        .bg(hsla(palette.background))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap_2()
                .px_3()
                .py_2()
                .bg(hsla(palette.subtle))
                .child(
                    div()
                        .min_w_0()
                        .text_role(TextRole::Mono, cx)
                        .text_color(hsla(palette.text))
                        .child(file.path.display().to_string()),
                )
                .child(
                    div()
                        .flex_none()
                        .text_role(TextRole::MonoSmall, cx)
                        .text_color(hsla(palette.muted))
                        .child(counts),
                ),
        )
        .child(
            div().flex().flex_col().py_2().children(
                file.diff
                    .iter()
                    .map(|line| diff_line(line, true, px(LINE), cx)),
            ),
        )
}

fn buttons(cx: &Context<EditorView>) -> Div {
    div()
        .flex()
        .flex_none()
        .justify_end()
        .gap(px(8.))
        .px(px(PADDING - 1.))
        .pt(px(14.))
        .pb(px(16.))
        .child(
            button(
                "accept-and-start",
                labels::ACCEPT_AND_START,
                ButtonKind::Secondary,
                cx,
            )
            .debug_selector(|| "accept-and-start".to_string())
            .on_click(cx.listener(|view, _, window, cx| view.send_the_choice(window, cx))),
        )
        .child(
            button("not-now", labels::NOT_NOW, ButtonKind::Primary, cx)
                .debug_selector(|| "not-now".to_string())
                .on_click(cx.listener(|view, _, window, cx| view.close_card(window, cx))),
        )
}
