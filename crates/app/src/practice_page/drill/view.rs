use std::time::Instant;

use gpui::{
    AnyElement, Context, Div, Entity, FontFeatures, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, Window, div, px, relative,
};
use gpui_component::Size;
use gpui_component::input::{Editor, EditorState};
use tako_protocol::practice::{ItemRef, ItemSource, Recall};
use tako_terminal::visible;

use super::{Drill, Step};
use crate::labels::practice as labels;
use crate::parts::button::{ButtonKind, button, text_button};
use crate::parts::repo_badge::{BadgeSize, badge_unless_scratch};
use crate::parts::working::working;
use crate::practice_page::{
    FIELD_CONTEXT, KEY_CONTEXT, PickFirst, PickSecond, PickThird, PracticePage, today,
};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const SIDE: f32 = 20.;
const LINE: f32 = 24.;
const LETTER: f32 = 7.2;
const NUMBERS_FROM: f32 = 16.;
const NARROWEST_NUMBERS: f32 = 23.;
const CODE_GAP: f32 = 15.;
const CLOCK: f32 = 28.;

impl PracticePage {
    pub(in crate::practice_page) fn the_open_drill(
        &self,
        window: &Window,
        cx: &Context<PracticePage>,
    ) -> Option<AnyElement> {
        let drill = self.drills.open()?;
        let now = cx.background_executor().now();
        let is_typing = gpui::Focusable::focus_handle(drill.yours.read(cx), cx).is_focused(window);
        let rates = |recall: Recall| {
            let item = drill.item.item.clone();
            move |page: &mut PracticePage, window: &mut Window, cx: &mut Context<PracticePage>| {
                page.rate_the_drill(&item, recall, window, cx)
            }
        };
        let (forgot, effort, easily) = (
            rates(Recall::Forgot),
            rates(Recall::WithEffort),
            rates(Recall::Easily),
        );
        let screen = div()
            .id("drill")
            .debug_selector(|| "drill".to_string())
            .key_context(if is_typing {
                FIELD_CONTEXT
            } else {
                KEY_CONTEXT
            })
            .track_focus(&drill.focus)
            .on_action(cx.listener(move |page, _: &PickFirst, window, cx| forgot(page, window, cx)))
            .on_action(
                cx.listener(move |page, _: &PickSecond, window, cx| effort(page, window, cx)),
            )
            .on_action(cx.listener(move |page, _: &PickThird, window, cx| easily(page, window, cx)))
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .w_full()
            .bg(hsla(cx.palette().background))
            .child(self.band(drill, now, cx))
            .child(file_bar(drill, cx))
            .child(self.code_and_results(drill, cx))
            .children(self.drill_footer(drill, now, cx));
        Some(screen.into_any_element())
    }

    fn band(&self, drill: &Drill, now: Instant, cx: &Context<PracticePage>) -> Div {
        let palette = cx.palette();
        let is_over = drill.clock.is_over(now);
        let question = visible(&drill.item.question);
        let (title, ask) = labels::title_and_ask(&question);
        let back = text_button(div().id("leave-the-drill"), labels::BACK_TO_PRACTICE, cx)
            .debug_selector(|| "leave-the-drill".to_string())
            .text_role(TextRole::Detail, cx)
            .text_color(hsla(palette.band_text))
            .on_click(cx.listener(|page, _, window, cx| page.leave_the_editor(window, cx)))
            .child(labels::BACK);
        let heading = div()
            .text_role(TextRole::Section, cx)
            .text_color(hsla(palette.band_blue))
            .child(labels::heading(&drill.item));
        let words = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .gap(px(4.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(20.))
                    .child(back)
                    .child(heading),
            )
            .child(
                div()
                    .text_role(TextRole::SectionTitle, cx)
                    .text_color(hsla(palette.band_text))
                    .child(title.to_string()),
            )
            .child(
                div()
                    .text_role(TextRole::Body, cx)
                    .text_color(hsla(palette.log_muted))
                    .child(ask.to_string()),
            );
        let (color, under) = if is_over {
            (palette.band_soon, labels::TIME_IS_UP)
        } else {
            (palette.band_text, labels::LEFT_OF_5_MINUTES)
        };
        let clock = div()
            .debug_selector(|| "drill-clock".to_string())
            .flex()
            .flex_col()
            .flex_none()
            .items_end()
            .gap(px(5.))
            .child(
                div()
                    .text_role(TextRole::Mono, cx)
                    .text_size(px(CLOCK))
                    .line_height(px(CLOCK + 6.))
                    .text_color(hsla(color))
                    .child(labels::time_left(drill.clock.left(now))),
            )
            .child(
                div()
                    .text_role(TextRole::Detail, cx)
                    .text_color(hsla(palette.log_muted))
                    .child(under),
            );
        let (share, line) = if is_over {
            (1., palette.band_soon)
        } else {
            (drill.clock.share_left(now), palette.band_blue)
        };
        div()
            .flex()
            .flex_col()
            .flex_none()
            .bg(hsla(palette.band))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(SIDE))
                    .px(px(SIDE))
                    .pt(px(14.))
                    .pb(px(10.))
                    .child(words)
                    .child(clock),
            )
            .child(
                div()
                    .h(px(3.))
                    .w_full()
                    .bg(hsla(palette.log_track))
                    .child(div().h_full().w(relative(share)).bg(hsla(line))),
            )
    }

    fn code_and_results(&self, drill: &Drill, cx: &Context<PracticePage>) -> AnyElement {
        let around = &drill.around;
        let count = count_lines(&drill.yours, cx);
        let first_of_yours = around.first_line + around.above.len();
        let last = first_of_yours + count + around.below.len();
        let numbers = numbers_wide(last);
        let read_only = |number: usize, line: &String| {
            row(number, numbers, cx).child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_color(hsla(cx.palette().muted))
                    .child(visible(line).replace('\t', "    ")),
            )
        };
        let above = around.above.iter().enumerate();
        let above = above.map(|(at, line)| read_only(around.first_line + at, line));
        let below = around.below.iter().enumerate();
        let below = below.map(|(at, line)| read_only(first_of_yours + count + at, line));
        let own_numbers = (first_of_yours..first_of_yours + count)
            .map(|number| div().h(px(LINE)).child(number.to_string()));
        let is_read_only = !drill.step.takes_your_code();
        let field = code_lines(&drill.yours, &YOUR_LINES, is_read_only, cx);
        let own = div()
            .debug_selector(|| "drill-yours".to_string())
            .flex()
            .flex_none()
            .bg(hsla(cx.palette().ice))
            .pl(px(NUMBERS_FROM))
            .gap(px(CODE_GAP))
            .child(numbers_column(numbers, cx).children(own_numbers))
            .child(field.flex_1().min_w_0());
        div()
            .id("drill-code")
            .debug_selector(|| "drill-code".to_string())
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&drill.scroll)
            .py(px(12.))
            .text_role(TextRole::Mono, cx)
            .line_height(px(LINE))
            .font_features(FontFeatures::disable_ligatures())
            .children(above)
            .child(own)
            .children(below)
            .children(self.drill_results(drill, cx))
            .into_any_element()
    }

    fn drill_footer(&self, drill: &Drill, now: Instant, cx: &Context<PracticePage>) -> Option<Div> {
        let palette = cx.palette();
        let item = drill.item.item.clone();
        let is_over = drill.clock.is_over(now);
        let (says, actions): (AnyElement, Vec<AnyElement>) = match &drill.step {
            Step::Compare(_) | Step::Rate(_) => return None,
            Step::Write | Step::LookAtTheCode | Step::Failed { .. } => {
                let has_failed = matches!(drill.step, Step::Failed { .. });
                let says = if is_over {
                    let day = drill.around.comes_back_late.as_deref();
                    labels::take_the_time_you_need(day, today())
                } else if has_failed {
                    labels::THE_CLOCK_GOES_ON.to_string()
                } else {
                    labels::NO_HELP.to_string()
                };
                let is_waiting = matches!(drill.step, Step::LookAtTheCode);
                let actions = vec![
                    self.show_the_code_button(&item, is_waiting, cx),
                    self.run_button(drill, !is_waiting && !has_failed, cx),
                ];
                (says.into_any_element(), actions)
            }
            Step::RunTheTest => {
                let command = drill.command();
                let says = command.map_or(labels::CHECKING.to_string(), |command| {
                    labels::running(&visible(command))
                });
                let line = div()
                    .debug_selector(|| "drill-running".to_string())
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .text_color(hsla(palette.text))
                    .child(div().flex_none().child(working(cx)))
                    .child(div().min_w_0().child(says));
                let stop = command.map(|_| self.stop_button(&item, cx));
                (line.into_any_element(), stop.into_iter().collect())
            }
            Step::Done(answered) => {
                let day = answered.result.comes_back.as_deref();
                let says = day.and_then(|day| labels::comes_back(day, today()));
                let says = says.map_or(String::new(), |says| format!("{says}."));
                (says.into_any_element(), vec![self.back_button(cx)])
            }
        };
        Some(
            div()
                .debug_selector(|| "drill-footer".to_string())
                .flex()
                .flex_none()
                .items_center()
                .gap(px(8.))
                .min_h(px(53.))
                .px(px(SIDE))
                .py(px(8.))
                .border_t_1()
                .border_color(hsla(palette.border))
                .text_role(TextRole::Detail, cx)
                .text_color(hsla(palette.muted))
                .child(div().flex_1().min_w_0().child(says))
                .children(actions),
        )
    }

    fn show_the_code_button(
        &self,
        item: &ItemRef,
        is_waiting: bool,
        cx: &Context<PracticePage>,
    ) -> AnyElement {
        let kind = if is_waiting {
            ButtonKind::Waiting
        } else {
            ButtonKind::Secondary
        };
        let item = item.clone();
        button("show-the-code", labels::SHOW_THE_CODE, kind, cx)
            .debug_selector(|| "show-the-code".to_string())
            .on_click(cx.listener(move |page, _, window, cx| page.show_the_code(&item, window, cx)))
            .into_any_element()
    }

    fn run_button(&self, drill: &Drill, can_run: bool, cx: &Context<PracticePage>) -> AnyElement {
        let text = match drill.command() {
            Some(_) => labels::RUN_THE_TEST,
            None => labels::CHECK_YOUR_CODE,
        };
        let kind = if can_run {
            ButtonKind::Primary
        } else {
            ButtonKind::Disabled
        };
        let item = drill.item.item.clone();
        button("run-the-test", text, kind, cx)
            .debug_selector(|| "run-the-test".to_string())
            .on_click(cx.listener(move |page, _, window, cx| page.run_the_test(&item, window, cx)))
            .into_any_element()
    }

    fn stop_button(&self, item: &ItemRef, cx: &Context<PracticePage>) -> AnyElement {
        let item = item.clone();
        button("stop-the-test", labels::STOP, ButtonKind::Secondary, cx)
            .debug_selector(|| "stop-the-test".to_string())
            .on_click(cx.listener(move |page, _, _, cx| page.stop_test(&item, cx)))
            .into_any_element()
    }

    fn back_button(&self, cx: &Context<PracticePage>) -> AnyElement {
        let text = labels::BACK_TO_PRACTICE;
        button("back-to-practice", text, ButtonKind::Primary, cx)
            .debug_selector(|| "back-to-practice".to_string())
            .on_click(cx.listener(|page, _, window, cx| page.leave_the_editor(window, cx)))
            .into_any_element()
    }
}

pub(super) struct CodeLook {
    pub role: TextRole,
    pub line: f32,
}

const YOUR_LINES: CodeLook = CodeLook {
    role: TextRole::Mono,
    line: LINE,
};

const EDITOR_CARET_ROOM: f32 = 2.;

pub(super) fn code_lines(
    code: &Entity<EditorState>,
    look: &CodeLook,
    is_read_only: bool,
    cx: &Context<PracticePage>,
) -> Div {
    let left = Size::Medium.input_px() + px(EDITOR_CARET_ROOM);
    let top = Size::Medium.input_py();
    let height = px(look.line * count_lines(code, cx) as f32);
    let editor = Editor::new(code)
        .aria_label(labels::YOUR_CODE)
        .readonly(is_read_only)
        .appearance(false)
        .bordered(false)
        .text_role(look.role, cx)
        .line_height(px(look.line))
        .size_full();
    let around_the_text = div()
        .absolute()
        .top(-top)
        .left(-left)
        .right(-Size::Medium.input_px())
        .h(height + top * 2.)
        .child(editor);
    div().relative().h(height).child(around_the_text)
}

fn count_lines(code: &Entity<EditorState>, cx: &Context<PracticePage>) -> usize {
    code.read(cx).value().split('\n').count()
}

fn file_bar(drill: &Drill, cx: &Context<PracticePage>) -> Div {
    let palette = cx.palette();
    let repo = drill.item.item.repo.as_ref();
    let badge = repo.and_then(|repo| badge_unless_scratch(&repo.0, BadgeSize::Medium, cx));
    let path = match &drill.item.source {
        ItemSource::Lines { path, .. } => visible(path),
        _ => String::new(),
    };
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(8.))
        .h(px(36.))
        .px(px(14.))
        .border_b_1()
        .border_color(hsla(palette.border))
        .bg(hsla(palette.sidebar))
        .children(badge)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_role(TextRole::Body, cx)
                .text_color(hsla(palette.text))
                .child(path),
        )
        .child(
            div()
                .flex_none()
                .text_role(TextRole::Detail, cx)
                .text_color(hsla(palette.muted))
                .child(labels::YOUR_REPO_STAYS),
        )
}

fn numbers_wide(last: usize) -> f32 {
    let digits = last.to_string().len();
    (digits as f32 * LETTER).max(NARROWEST_NUMBERS)
}

fn row(number: usize, numbers: f32, cx: &Context<PracticePage>) -> Div {
    div()
        .flex()
        .flex_none()
        .h(px(LINE))
        .pl(px(NUMBERS_FROM))
        .gap(px(CODE_GAP))
        .child(numbers_column(numbers, cx).child(number.to_string()))
}

fn numbers_column(width: f32, cx: &Context<PracticePage>) -> Div {
    div()
        .flex()
        .flex_col()
        .flex_none()
        .items_end()
        .w(px(width))
        .text_color(hsla(cx.palette().muted))
}
