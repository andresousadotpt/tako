use gpui::prelude::FluentBuilder;
use gpui::{
    Context, Div, InteractiveElement, ParentElement, Pixels, SharedString, Stateful,
    StatefulInteractiveElement, Styled, div, px,
};
use jiff::ZonedDateTime;
use tako_protocol::task::{Compare, CompareOutcome, PinKind};

use crate::compare_card::columns::{self, Column, Line, Mark, Tone};
use crate::compare_card::{CompareCards, FoldOrOpen, KEY_CONTEXT};
use crate::labels;
use crate::parts::button::{ButtonKind, NamedButton, button, text_button};
use crate::parts::line_under_a_card::line_under_a_card;
use crate::parts::tag::{TagKind, tag};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const INNER_CORNERS: Pixels = px(11.);
const MARK_WIDTH: Pixels = px(16.);

impl CompareCards {
    pub fn card(&self, compare: &Compare, cx: &Context<CompareCards>) -> Div {
        let palette = cx.palette();
        let focus_ring = hsla(palette.active);
        let is_unfolded = self.is_unfolded(compare);
        let toggled = compare.clone();
        let card = div()
            .id(SharedString::from(format!("compare-{}", compare.compare.0)))
            .debug_selector(|| "compare-card".to_string())
            .key_context(KEY_CONTEXT)
            .when_some(self.focus.get(&compare.compare), |card, focus| {
                card.track_focus(focus)
            })
            .on_action(cx.listener(move |cards, _: &FoldOrOpen, _, cx| {
                cards.fold_or_open(&toggled, cx);
            }))
            .flex()
            .flex_col()
            .rounded(px(12.))
            .border_1()
            .border_color(hsla(palette.border))
            .bg(hsla(palette.raised))
            .focus_visible(move |style| style.border_color(focus_ring))
            .child(self.head(compare, is_unfolded, cx))
            .when(is_unfolded, |card| {
                card.child(why(compare, cx))
                    .child(self.columns(compare, cx))
                    .child(self.foot(compare, cx))
            });
        let trouble = self
            .trouble
            .as_ref()
            .filter(|(troubled, _)| *troubled == compare.compare)
            .map(|(_, text)| {
                line_under_a_card(text.clone(), palette.error, cx)
                    .debug_selector(|| "compare-trouble".to_string())
            });
        div().child(card).children(trouble)
    }

    fn head(
        &self,
        compare: &Compare,
        is_unfolded: bool,
        cx: &Context<CompareCards>,
    ) -> Stateful<Div> {
        let palette = cx.palette();
        let (kind, head) = match compare.outcome() {
            CompareOutcome::NotChecked => (TagKind::Quiet, palette.subtle),
            CompareOutcome::Gap => (TagKind::Outline, palette.ice),
            CompareOutcome::Right | CompareOutcome::Close | CompareOutcome::Surprise => {
                (TagKind::Filled, palette.ice)
            }
        };
        let toggled = compare.clone();
        div()
            .id("compare-head")
            .button_named(labels::compare::outcome(compare))
            .debug_selector(|| "compare-head".to_string())
            .flex()
            .items_center()
            .gap_2()
            .px_4()
            .py_3()
            .rounded_t(INNER_CORNERS)
            .when(!is_unfolded, |head| head.rounded_b(INNER_CORNERS))
            .bg(hsla(head))
            .cursor_pointer()
            .on_click(cx.listener(move |cards, _, _, cx| cards.fold_or_open(&toggled, cx)))
            .child(tag(labels::compare::outcome(compare), kind, cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_role(TextRole::Detail, cx)
                    .text_color(hsla(palette.muted))
                    .children(labels::compare::how_sure(compare)),
            )
            .child(
                div()
                    .flex_none()
                    .text_role(TextRole::Small, cx)
                    .text_color(hsla(palette.muted))
                    .child(labels::compare::SIDE_BY_SIDE),
            )
    }

    fn columns(&self, compare: &Compare, cx: &Context<CompareCards>) -> Div {
        div()
            .flex()
            .gap_2()
            .px_4()
            .pb(px(14.))
            .child(self.column(
                "compare-guess",
                labels::compare::YOUR_GUESS.to_string(),
                &columns::your_guess(compare),
                (compare, PinKind::Guess),
                cx,
            ))
            .child(self.column(
                "compare-result",
                labels::compare::what_the_arm_did(compare),
                &columns::what_the_arm_did(compare),
                (compare, PinKind::Surprise),
                cx,
            ))
    }

    fn column(
        &self,
        id: &'static str,
        title: String,
        column: &Column,
        (compare, kind): (&Compare, PinKind),
        cx: &Context<CompareCards>,
    ) -> Stateful<Div> {
        let palette = cx.palette();
        let shows_every_file = self.shows_every_file.contains(&compare.compare);
        let hidden = if shows_every_file { 0 } else { column.hidden() };
        let pin = self.pin_to_show(compare, kind, cx).cloned();
        let arm = compare.by.arm.clone();
        let lines = column.shown(shows_every_file).iter();
        div()
            .id(id)
            .debug_selector(move || id.to_string())
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .gap_1()
            .px_3()
            .py(px(10.))
            .rounded(px(8.))
            .border_1()
            .border_color(hsla(palette.border))
            .bg(hsla(palette.subtle))
            .when_some(pin, |shape, pin| {
                shape
                    .button_named(title.clone())
                    .cursor_pointer()
                    .on_click(cx.listener(move |cards, _, _, cx| cards.show_pin(&pin, &arm, cx)))
            })
            .child(
                div()
                    .text_role(TextRole::Small, cx)
                    .text_color(hsla(palette.muted))
                    .child(title),
            )
            .children(lines.map(|line| draw_line(line, column, cx)))
            .children((hidden > 0).then(|| self.show_more(id, hidden, compare, cx)))
    }

    fn show_more(
        &self,
        column: &'static str,
        hidden: usize,
        compare: &Compare,
        cx: &Context<CompareCards>,
    ) -> Stateful<Div> {
        let compare = compare.compare.clone();
        text_button(
            div().id("show-more"),
            labels::compare::show_more(hidden),
            cx,
        )
        .debug_selector(move || format!("{column}-more"))
        .ml(MARK_WIDTH)
        .text_role(TextRole::Button, cx)
        .line_height(px(16.))
        .text_color(hsla(cx.palette().tako_blue_text))
        .child(labels::compare::show_more(hidden))
        .on_click(cx.listener(move |cards, _, _, cx| {
            cx.stop_propagation();
            cards.show_every_file(compare.clone(), cx);
        }))
    }

    fn foot(&self, compare: &Compare, cx: &Context<CompareCards>) -> Div {
        let palette = cx.palette();
        let today = ZonedDateTime::now().date();
        let practice = compare
            .practice_due
            .as_deref()
            .and_then(|due| labels::compare::saved_for_practice(due, today));
        div()
            .flex()
            .items_center()
            .gap(px(6.))
            .px_4()
            .py(px(10.))
            .rounded_b(INNER_CORNERS)
            .border_t_1()
            .border_color(hsla(palette.border))
            .bg(hsla(palette.subtle))
            .children(compare.is_open().then(|| self.got_it_button(compare, cx)))
            .children(self.follow_up_button(compare, cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_right()
                    .text_role(TextRole::Small, cx)
                    .text_color(hsla(palette.tako_blue_text))
                    .children(practice),
            )
    }

    fn got_it_button(&self, compare: &Compare, cx: &Context<CompareCards>) -> Stateful<Div> {
        let is_closing = self.closing.contains(&compare.compare);
        let kind = if is_closing {
            ButtonKind::Disabled
        } else {
            ButtonKind::Primary
        };
        let compare = compare.compare.clone();
        button("got-it", labels::compare::GOT_IT, kind, cx)
            .debug_selector(|| "got-it".to_string())
            .text_role(TextRole::Button, cx)
            .when(!is_closing, |button| {
                button.on_click(cx.listener(move |cards, _, _, cx| cards.got_it(&compare, cx)))
            })
    }

    fn follow_up_button(
        &self,
        compare: &Compare,
        cx: &Context<CompareCards>,
    ) -> Option<Stateful<Div>> {
        let question = compare.follow_up.clone()?;
        let can_ask = self.can_ask(&compare.by.arm, cx);
        let kind = if can_ask {
            ButtonKind::Secondary
        } else {
            ButtonKind::Waiting
        };
        let compare = compare.clone();
        Some(
            button("follow-up", question, kind, cx)
                .debug_selector(|| "follow-up".to_string())
                .flex_shrink(1.)
                .min_w_0()
                .truncate()
                .when(can_ask, |button| {
                    button.on_click(
                        cx.listener(move |cards, _, _, cx| cards.ask_the_arm(&compare, cx)),
                    )
                }),
        )
    }
}

fn why(compare: &Compare, cx: &Context<CompareCards>) -> Div {
    if compare.outcome() == CompareOutcome::NotChecked {
        return not_checked(compare, cx);
    }
    let palette = cx.palette();
    div()
        .flex()
        .flex_col()
        .gap(px(6.))
        .px_4()
        .pt(px(14.))
        .pb_3()
        .child(
            div()
                .text_role(TextRole::Button, cx)
                .text_color(hsla(palette.muted))
                .child(labels::compare::WHY_IT_MATTERS),
        )
        .child(
            div()
                .text_role(TextRole::Message, cx)
                .text_color(hsla(palette.text))
                .child(compare.why.clone()),
        )
}

fn not_checked(compare: &Compare, cx: &Context<CompareCards>) -> Div {
    div()
        .debug_selector(|| "compare-not-checked".to_string())
        .px_4()
        .pt(px(10.))
        .pb_2()
        .text_role(TextRole::Body, cx)
        .text_color(hsla(cx.palette().text))
        .child(labels::compare::nobody_checked(compare))
}

fn draw_line(line: &Line, column: &Column, cx: &Context<CompareCards>) -> Div {
    let palette = cx.palette();
    let color = match line.tone {
        Tone::Plain => palette.text,
        Tone::NoGuess => palette.label,
        Tone::Wrong => palette.muted,
    };
    let mark = match line.mark {
        Some(Mark::Right) => Some(("✓", palette.text)),
        Some(Mark::Surprise) => Some(("✦", palette.tako_blue_text)),
        None => None,
    };
    let text = div()
        .flex_1()
        .min_w_0()
        .when(column.is_a_list, |text| {
            text.truncate().text_ellipsis_start()
        })
        .child(line.text.clone());
    div()
        .flex()
        .text_role(TextRole::Body, cx)
        .text_color(hsla(color))
        .when(column.has_marks, |row| {
            row.child(
                div()
                    .flex_none()
                    .w(MARK_WIDTH)
                    .children(mark.map(|(mark, color)| div().text_color(hsla(color)).child(mark))),
            )
        })
        .child(text)
}
