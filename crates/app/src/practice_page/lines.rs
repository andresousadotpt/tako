use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, AppContext, Context, Div, DragMoveEvent, InteractiveElement, IntoElement,
    ParentElement, Render, StatefulInteractiveElement, Styled, Window, div, px,
};
use gpui_component::Icon;
use gpui_kit_assets::IconName;
use tako_protocol::practice::{ItemRef, PracticeAnswerResult, PracticeItem, RightAnswer};
use tako_terminal::visible;

use super::{Card, LINE_CONTEXT, Line, MoveLineDown, MoveLineUp, PracticePage};
use crate::labels::practice as labels;
use crate::parts::grip::{GripSize, grip};
use crate::parts::raised::lifted;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const FADED: f32 = 0.4;

#[derive(Clone)]
struct DraggedLine {
    item: ItemRef,
    was: usize,
    text: String,
}

impl PracticePage {
    pub(super) fn lines_to_order(
        &self,
        item: &PracticeItem,
        lines: &[Line],
        cx: &Context<PracticePage>,
    ) -> AnyElement {
        let rows = lines.iter().map(|line| self.line(item, line, cx));
        div()
            .debug_selector(|| "practice-lines".to_string())
            .flex()
            .flex_col()
            .gap(px(6.))
            .children(rows)
            .into_any_element()
    }

    fn line(
        &self,
        item: &PracticeItem,
        line: &Line,
        cx: &Context<PracticePage>,
    ) -> impl IntoElement {
        let palette = cx.palette();
        let ring = hsla(palette.active);
        let was = line.was;
        let item = &item.item;
        let dragged = DraggedLine {
            item: item.clone(),
            was,
            text: visible(&line.text),
        };
        let is_dragged = cx.has_active_drag() && self.dragged_line == Some((item.clone(), was));
        let (over, up, down) = (item.clone(), item.clone(), item.clone());
        row(cx)
            .id(("practice-line", was))
            .debug_selector(move || format!("practice-line-{was}"))
            .key_context(LINE_CONTEXT)
            .track_focus(&line.focus)
            .cursor_grab()
            .when(is_dragged, |row| row.opacity(FADED))
            .focus_visible(move |style| style.border_color(ring))
            .on_drag(dragged, |dragged, _, _, cx| cx.new(|_| dragged.clone()))
            .on_drag_move(
                cx.listener(move |page, event: &DragMoveEvent<DraggedLine>, _, cx| {
                    let dragged = event.drag(cx).clone();
                    if dragged.item == over && event.bounds.contains(&event.event.position) {
                        page.move_line_to(&over, dragged.was, was, cx);
                    }
                }),
            )
            .on_drop(cx.listener(|page, _: &DraggedLine, _, cx| {
                page.dragged_line = None;
                cx.notify();
            }))
            .on_action(
                cx.listener(move |page, _: &MoveLineUp, _, cx| page.move_line_by(&up, was, -1, cx)),
            )
            .on_action(cx.listener(move |page, _: &MoveLineDown, _, cx| {
                page.move_line_by(&down, was, 1, cx)
            }))
            .child(grip(GripSize::Small, hsla(palette.muted)))
            .child(code(&line.text, cx))
    }

    fn move_line_to(
        &mut self,
        item: &ItemRef,
        was: usize,
        target: usize,
        cx: &mut Context<PracticePage>,
    ) {
        self.dragged_line = Some((item.clone(), was));
        let place = |lines: &[Line], was: usize| lines.iter().position(|line| line.was == was);
        let Some(lines) = self.lines_of(item) else {
            return;
        };
        if let (Some(from), Some(to)) = (place(lines, was), place(lines, target))
            && from != to
        {
            let line = lines.remove(from);
            lines.insert(to, line);
        }
        cx.notify();
    }

    pub(super) fn move_line_by(
        &mut self,
        item: &ItemRef,
        was: usize,
        step: isize,
        cx: &mut Context<PracticePage>,
    ) {
        let Some(lines) = self.lines_of(item) else {
            return;
        };
        let from = lines.iter().position(|line| line.was == was);
        let to = from.and_then(|from| from.checked_add_signed(step));
        if let (Some(from), Some(to)) = (from, to.filter(|to| *to < lines.len())) {
            lines.swap(from, to);
            cx.notify();
        }
    }

    fn lines_of(&mut self, item: &ItemRef) -> Option<&mut Vec<Line>> {
        let open = self.card(item).and_then(Card::open)?;
        (!open.is_sending).then_some(&mut open.lines)
    }
}

pub(super) fn answered_lines(
    yours: &[String],
    result: &PracticeAnswerResult,
    cx: &Context<PracticePage>,
) -> AnyElement {
    let right = match &result.right {
        Some(RightAnswer::Order { lines }) => lines.as_slice(),
        _ => yours,
    };
    let palette = cx.palette();
    let rows = places(right, yours).into_iter().zip(right).enumerate();
    let rows = rows.map(|(place, (was, line))| {
        if was == place {
            return row(cx).child(code(line, cx)).child(
                Icon::new(IconName::Check)
                    .size(px(13.))
                    .text_color(hsla(palette.success)),
            );
        }
        row(cx)
            .border_color(hsla(palette.error_border))
            .bg(hsla(palette.error_box))
            .child(code(line, cx).text_color(hsla(palette.error)))
            .child(
                div()
                    .flex_none()
                    .text_role(TextRole::Small, cx)
                    .text_color(hsla(palette.error))
                    .child(labels::was_line(was)),
            )
    });
    div()
        .debug_selector(|| "practice-answered".to_string())
        .flex()
        .flex_col()
        .gap(px(6.))
        .children(rows)
        .into_any_element()
}

fn places(right: &[String], yours: &[String]) -> Vec<usize> {
    let mut is_taken: Vec<bool> = right
        .iter()
        .zip(yours)
        .map(|(one, two)| one == two)
        .collect();
    let place = |(at, line): (usize, &String)| {
        if yours.get(at) == Some(line) {
            return at;
        }
        let free = yours.iter().enumerate().position(|(place, own)| {
            own == line && !is_taken.get(place).copied().unwrap_or_default()
        });
        if let Some(taken) = free.and_then(|free| is_taken.get_mut(free)) {
            *taken = true;
        }
        free.unwrap_or(at)
    };
    right.iter().enumerate().map(place).collect()
}

fn row(cx: &Context<impl Sized>) -> Div {
    let palette = cx.palette();
    div()
        .flex()
        .items_center()
        .gap(px(8.))
        .h(px(30.))
        .px(px(10.))
        .rounded(px(6.))
        .border_1()
        .border_color(hsla(palette.border_strong))
        .bg(hsla(palette.background))
}

fn code(line: &str, cx: &Context<impl Sized>) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .truncate()
        .text_role(TextRole::MonoSmall, cx)
        .text_color(hsla(cx.palette().text))
        .child(visible(line.trim_end()))
}

impl Render for DraggedLine {
    fn render(&mut self, _: &mut Window, cx: &mut Context<DraggedLine>) -> impl IntoElement {
        let shape = row(cx).max_w(px(320.));
        lifted(shape, cx)
            .child(grip(GripSize::Small, hsla(cx.palette().tako_blue_text)))
            .child(code(&self.text, cx))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_line_says_where_you_put_it() {
        let lines = |lines: [&str; 4]| lines.map(str::to_string);
        let right = lines(["a", "b", "c", "d"]);
        assert_eq!(places(&right, &lines(["a", "c", "b", "d"])), [0, 2, 1, 3]);
        let twice = lines(["a", "}", "b", "}"]);
        assert_eq!(places(&twice, &lines(["}", "a", "b", "}"])), [1, 0, 2, 3]);
    }
}
