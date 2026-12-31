use gpui::{Context, Div, InteractiveElement, ParentElement, Styled, div, px};

use super::view::Room;
use super::{Month, ProgressPage};
use crate::labels::progress as labels;
use crate::theme::palette::Color;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const BIG: f32 = 22.;

struct Number {
    id: &'static str,
    label: &'static str,
    shown: String,
    color: Color,
    says: String,
}

pub(super) fn numbers(month: &Month, room: Room, cx: &Context<ProgressPage>) -> Div {
    let columns = match room {
        Room::Wide => 5,
        Room::Narrow => 3,
    };
    let cards = in_the_month(month, cx).map(|number| card(number, cx));
    div()
        .grid()
        .flex_none()
        .grid_cols(columns)
        .gap(px(12.))
        .children(cards)
}

fn in_the_month(month: &Month, cx: &Context<ProgressPage>) -> [Number; 5] {
    let palette = cx.palette();
    let first_day = month.first_day;
    let numbers = &month.numbers;
    let right = numbers.predictions.this_month;
    let practice = numbers.practice;
    let took = numbers.learning_took;
    [
        Number {
            id: "number-shipped",
            label: labels::SHIPPED,
            shown: labels::pull_requests(numbers.shipped.pull_requests),
            color: palette.text,
            says: labels::merged_in(numbers.shipped.repos),
        },
        Number {
            id: "number-predictions",
            label: labels::PREDICTIONS_RIGHT,
            shown: labels::percent(right),
            color: match right.percent {
                Some(_) => palette.tako_blue_text,
                None => palette.muted,
            },
            says: labels::against_last_month(right, numbers.predictions.last_month, first_day),
        },
        Number {
            id: "number-concepts",
            label: labels::CONCEPTS_PROVEN,
            shown: numbers.concepts.proven.to_string(),
            color: palette.text,
            says: labels::new_concepts(numbers.concepts.proven, numbers.concepts.new),
        },
        Number {
            id: "number-practice",
            label: labels::PRACTICE,
            shown: labels::items(practice.items),
            color: palette.text,
            says: labels::most(practice.most).to_string(),
        },
        Number {
            id: "number-learning",
            label: labels::LEARNING_TOOK,
            shown: labels::time(took.seconds_in_tasks),
            color: palette.text,
            says: labels::in_tasks_and_practice(took.seconds_in_practice),
        },
    ]
}

fn card(number: Number, cx: &Context<ProgressPage>) -> Div {
    let palette = cx.palette();
    let id = number.id;
    div()
        .debug_selector(move || id.to_string())
        .flex()
        .flex_col()
        .min_h(px(98.))
        .px(px(16.))
        .pt(px(16.))
        .pb(px(14.))
        .rounded(px(10.))
        .border_1()
        .border_color(hsla(palette.border))
        .bg(hsla(palette.background))
        .child(
            div()
                .text_role(TextRole::Section, cx)
                .text_color(hsla(palette.muted))
                .child(number.label),
        )
        .child(
            div()
                .mt(px(5.))
                .text_role(TextRole::Hero, cx)
                .text_size(px(BIG))
                .text_color(hsla(number.color))
                .child(number.shown),
        )
        .child(
            div()
                .mt(px(5.))
                .text_role(TextRole::Detail, cx)
                .text_color(hsla(palette.muted))
                .child(number.says),
        )
}
