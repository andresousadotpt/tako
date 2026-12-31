use gpui::{
    AnyElement, Context, Div, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, px,
};
use tako_protocol::practice::{PracticeReply, RatingDays, Recall, Tried, Verdict};

use super::view::{CodeLook, code_lines};
use super::{Drill, Step};
use crate::labels::practice as labels;
use crate::practice_page::rows::{
    CODE_LINE, code_box, failed_test_box, rating_row, right_box, small_gray, text_under,
};
use crate::practice_page::{Answered, PracticePage, today};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const SIDE: f32 = 20.;
const SMALL_LINES: CodeLook = CodeLook {
    role: TextRole::MonoSmall,
    line: CODE_LINE,
};

impl PracticePage {
    pub(super) fn drill_results(&self, drill: &Drill, cx: &Context<PracticePage>) -> Option<Div> {
        let palette = cx.palette();
        let mut results: Vec<AnyElement> = match &drill.step {
            Step::Write | Step::RunTheTest | Step::LookAtTheCode => Vec::new(),
            Step::Failed { output } => {
                let failed = failed_test_box(output, cx)
                    .border_1()
                    .border_color(hsla(palette.error_border));
                vec![failed.into_any_element()]
            }
            Step::Compare(answered) | Step::Rate(answered) => {
                let mut results = vec![line(labels::THE_TEST_CANT_RUN, cx).into_any_element()];
                results.extend(what_the_code_says(drill, answered, cx));
                results.push(self.drill_ratings(drill, answered, cx));
                results
            }
            Step::Done(answered) => how_it_went(drill, answered, cx),
        };
        results.extend(drill.trouble.as_ref().map(|trouble| {
            line(trouble, cx)
                .debug_selector(|| "drill-trouble".to_string())
                .text_color(hsla(palette.error))
                .into_any_element()
        }));
        (!results.is_empty()).then(|| {
            div()
                .debug_selector(|| "drill-results".to_string())
                .flex()
                .flex_col()
                .flex_none()
                .gap(px(10.))
                .px(px(SIDE))
                .pt(px(SIDE))
                .pb(px(8.))
                .children(results)
        })
    }

    fn drill_ratings(
        &self,
        drill: &Drill,
        answered: &Answered,
        cx: &Context<PracticePage>,
    ) -> AnyElement {
        let days = match &answered.result.verdict {
            Verdict::RateYourself { days } => days.as_ref(),
            _ => None,
        };
        let day =
            |of: fn(&RatingDays) -> &str| days.and_then(|days| labels::in_days(of(days), today()));
        let rows = [
            (labels::FORGOT, Recall::Forgot, day(|days| &days.forgot)),
            (
                labels::WITH_EFFORT,
                Recall::WithEffort,
                day(|days| &days.with_effort),
            ),
            (labels::EASILY, Recall::Easily, day(|days| &days.easily)),
        ];
        let rows = rows
            .into_iter()
            .enumerate()
            .map(|(place, (text, recall, day))| {
                let item = drill.item.item.clone();
                rating_row(place, text, day, cx)
                    .flex_1()
                    .h(px(29.))
                    .on_click(cx.listener(move |page, _, window, cx| {
                        page.rate_the_drill(&item, recall, window, cx)
                    }))
            });
        div()
            .debug_selector(|| "practice-ratings".to_string())
            .flex()
            .gap(px(8.))
            .children(rows)
            .into_any_element()
    }
}

fn how_it_went(drill: &Drill, answered: &Answered, cx: &Context<PracticePage>) -> Vec<AnyElement> {
    let result = &answered.result;
    let has_passed = matches!(result.tried, Some(Tried::Passed { .. }));
    let is_the_same = matches!(answered.reply, PracticeReply::Drill { .. })
        && matches!(result.verdict, Verdict::Right | Verdict::Close { .. });
    if is_the_same && !has_passed {
        return vec![right_box(labels::RIGHT, cx).into_any_element()];
    }
    let mut results = Vec::new();
    if has_passed {
        results.push(right_box(labels::THE_TEST_PASSED, cx).into_any_element());
    }
    results.extend(what_the_code_says(drill, answered, cx));
    if matches!(answered.reply, PracticeReply::ShowCode) {
        results.push(line(labels::REBUILD_IT_TOMORROW, cx).into_any_element());
    }
    results
}

fn what_the_code_says(
    drill: &Drill,
    answered: &Answered,
    cx: &Context<PracticePage>,
) -> Vec<AnyElement> {
    let Some(says) = &drill.says else {
        return vec![
            small_gray(labels::THE_CODE_IS_GONE, cx).into_any_element(),
            text_under(&answered.result.answer, cx).into_any_element(),
        ];
    };
    let code = code_box("", cx)
        .debug_selector(|| "what-the-code-says".to_string())
        .child(code_lines(says, &SMALL_LINES, true, cx));
    vec![
        small_gray(labels::WHAT_THE_CODE_SAYS, cx).into_any_element(),
        code.into_any_element(),
    ]
}

fn line(text: &str, cx: &Context<PracticePage>) -> Div {
    div()
        .text_role(TextRole::Body, cx)
        .text_color(hsla(cx.palette().text))
        .child(text.to_string())
}
