use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, Context, Div, ElementId, InteractiveElement, IntoElement, ParentElement,
    SharedString, Stateful, StatefulInteractiveElement, Styled, Window, div, px,
};
use gpui_component::Size;
use gpui_component::input::{Input, Textarea};
use tako_protocol::practice::{
    Asks, ItemSource, PracticeAnswerResult, PracticeItem, PracticeReply, RatingDays, RightAnswer,
    Verdict,
};
use tako_terminal::{visible, visible_lines};

use super::rows::{
    CODE_LINE, ChoiceLook, choice_row, code_box, diff_box, error_box, one_gap_box, rating_row,
    right_box, small_gray, text_under, wrong_box,
};
use super::test_run::{what_enter_runs, what_the_test_said};
use super::{
    Answered, Card, ClosePopover, FIELD_CONTEXT, Field, Flip, KEY_CONTEXT, Open, PickFirst,
    PickFourth, PickSecond, PickThird, PracticePage, Stage, today,
};
use crate::labels::practice as labels;
use crate::parts::button::{ButtonKind, NamedButton, button};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

pub(super) const SHORTEST_CARD: f32 = 352.;
const FLASHCARD: f32 = 120.;
const GAP_IN_THE_CODE: &str = "____";

pub(super) fn id_of(part: &str, item: &PracticeItem) -> SharedString {
    format!("{part}-{}", item.item.name).into()
}

impl PracticePage {
    pub(super) fn draw(
        &self,
        card: &Card,
        window: &Window,
        cx: &Context<PracticePage>,
    ) -> AnyElement {
        if let Stage::Aside(to) = card.stage {
            return self.aside(card, to, cx).into_any_element();
        }
        if matches!(card.item.asks, Asks::Drill { .. }) {
            return self.drill_card(card, cx);
        }
        let palette = cx.palette();
        let item = &card.item;
        let focus_ring = hsla(palette.active);
        let body = match &card.stage {
            Stage::Open(open) => self.open_body(card, open, window, cx),
            Stage::Done(answered) => done_body(item, answered, cx),
            Stage::Aside(_) => Vec::new(),
        };
        self.that_takes_keys(card, window, cx)
            .on_action(cx.listener(|page, _: &ClosePopover, _, cx| page.close_popovers(cx)))
            .flex()
            .flex_col()
            .min_w_0()
            .min_h(px(SHORTEST_CARD))
            .p(px(15.))
            .gap(px(10.))
            .rounded(px(12.))
            .border_1()
            .border_color(hsla(palette.border))
            .bg(hsla(palette.raised))
            .focus_visible(move |style| style.border_color(focus_ring))
            .child(self.top(item, cx))
            .children(body)
            .children(trouble(card, cx))
            .child(div().flex_1())
            .children(comes_back(card, cx))
            .child(self.footer(card, cx))
            .into_any_element()
    }

    pub(super) fn that_takes_keys(
        &self,
        card: &Card,
        window: &Window,
        cx: &Context<PracticePage>,
    ) -> Stateful<Div> {
        let item = &card.item;
        let context = if self.is_typing(card, window, cx) {
            FIELD_CONTEXT
        } else {
            KEY_CONTEXT
        };
        let id = id_of("practice", item);
        let selector = id.to_string();
        let picks = |place: usize| {
            let item = item.item.clone();
            move |page: &mut PracticePage, window: &mut Window, cx: &mut Context<PracticePage>| {
                page.pick(&item, place, window, cx)
            }
        };
        let (first, second, third, fourth) = (picks(0), picks(1), picks(2), picks(3));
        let flipped = item.item.clone();
        div()
            .id(id)
            .debug_selector(move || selector)
            .key_context(context)
            .track_focus(&card.focus)
            .on_action(cx.listener(move |page, _: &Flip, _, cx| page.flip(&flipped, cx)))
            .on_action(cx.listener(move |page, _: &PickFirst, window, cx| first(page, window, cx)))
            .on_action(
                cx.listener(move |page, _: &PickSecond, window, cx| second(page, window, cx)),
            )
            .on_action(cx.listener(move |page, _: &PickThird, window, cx| third(page, window, cx)))
            .on_action(
                cx.listener(move |page, _: &PickFourth, window, cx| fourth(page, window, cx)),
            )
    }

    fn is_typing(&self, card: &Card, window: &Window, cx: &Context<PracticePage>) -> bool {
        use gpui::Focusable;
        let Stage::Open(open) = &card.stage else {
            return false;
        };
        open.field.as_ref().is_some_and(|field| match field {
            Field::Words(field) => field.read(cx).focus_handle(cx).is_focused(window),
            Field::Gap(field) => field.read(cx).focus_handle(cx).is_focused(window),
        })
    }

    fn top(&self, item: &PracticeItem, cx: &Context<PracticePage>) -> Div {
        let palette = cx.palette();
        let question = match (&item.source, item.has_changed) {
            (ItemSource::Lines { path, .. }, true) => labels::what_changed_in(&visible(path)),
            _ => visible(&item.question),
        };
        div()
            .flex()
            .flex_col()
            .gap(px(5.))
            .child(
                div()
                    .text_role(TextRole::Section, cx)
                    .text_color(hsla(palette.tako_blue_text))
                    .child(labels::heading(item)),
            )
            .child(
                div()
                    .text_role(TextRole::Label, cx)
                    .text_color(hsla(palette.text))
                    .child(question),
            )
    }

    fn open_body(
        &self,
        card: &Card,
        open: &Open,
        window: &Window,
        cx: &Context<PracticePage>,
    ) -> Vec<AnyElement> {
        let item = &card.item;
        if let Some(compared) = &open.compared {
            return self.compare_it_yourself(item, compared, cx);
        }
        let mut body = shown_above(item, cx);
        body.extend(self.answers(card, open, window, cx));
        body
    }

    pub(super) fn answers(
        &self,
        card: &Card,
        open: &Open,
        window: &Window,
        cx: &Context<PracticePage>,
    ) -> Vec<AnyElement> {
        let item = &card.item;
        let mut body = Vec::new();
        match &item.asks {
            Asks::Rating { back, days } => {
                body.push(self.flashcard(item, back, open.is_flipped, cx));
                if open.is_flipped {
                    body.push(self.ratings(item, Some(days), cx));
                }
            }
            Asks::Choice { choices } => body.push(self.choices(item, choices, cx)),
            Asks::Order { .. } => {
                body.push(self.lines_to_order(item, &open.lines, cx));
                body.push(self.check_button(item, open, cx));
            }
            Asks::Words => {
                if let Some(Field::Words(field)) = &open.field {
                    let is_focused = self.is_typing(card, window, cx);
                    let field = Textarea::new(field)
                        .appearance(false)
                        .readonly(open.is_sending)
                        .text_role(TextRole::Body, cx);
                    body.push(
                        words_box(is_focused, cx)
                            .child(field_in(field, cx))
                            .into_any_element(),
                    );
                }
                body.push(self.check_button(item, open, cx));
            }
            Asks::Drill { .. } => {}
            Asks::Gap {
                command: Some(command),
            } if open.is_sending => {
                body.extend(
                    open.reply(item, cx)
                        .map(|yours| what_you_wrote(item, &yours, cx))
                        .into_iter()
                        .flatten(),
                );
                body.extend(self.running(item, command, cx));
            }
            Asks::Gap { command } => {
                if let (Some(Field::Gap(field)), Some(code)) = (&open.field, &item.code) {
                    let field = Input::new(field)
                        .appearance(false)
                        .p_0()
                        .text_role(TextRole::MonoSmall, cx);
                    let is_focused = self.is_typing(card, window, cx);
                    body.push(code_with_a_field(code, field, is_focused, cx));
                }
                body.push(match command {
                    Some(command) => what_enter_runs(command, cx),
                    None => self.check_button(item, open, cx),
                });
            }
        }
        body
    }

    fn flashcard(
        &self,
        item: &PracticeItem,
        back: &str,
        is_flipped: bool,
        cx: &Context<PracticePage>,
    ) -> AnyElement {
        let palette = cx.palette();
        let flipped = item.item.clone();
        let (text, color) = if is_flipped {
            (visible_lines(back), palette.text)
        } else {
            (labels::SPACE_TO_FLIP.to_string(), palette.muted)
        };
        div()
            .id(id_of("flip", item))
            .button_named(text.clone())
            .debug_selector(|| "flashcard".to_string())
            .flex()
            .items_center()
            .min_h(px(if is_flipped { 92. } else { FLASHCARD }))
            .px(px(13.))
            .py(px(10.))
            .rounded(px(8.))
            .border_1()
            .border_color(hsla(palette.ice))
            .bg(hsla(palette.ice))
            .when(is_flipped, |side| {
                side.border_color(hsla(palette.ice_strong))
            })
            .when(!is_flipped, Styled::justify_center)
            .cursor_pointer()
            .text_role(TextRole::Body, cx)
            .text_color(hsla(color))
            .on_click(cx.listener(move |page, _, _, cx| page.flip(&flipped, cx)))
            .child(div().min_w_0().child(text))
            .into_any_element()
    }

    fn ratings(
        &self,
        item: &PracticeItem,
        days: Option<&RatingDays>,
        cx: &Context<PracticePage>,
    ) -> AnyElement {
        let day = |day: fn(&RatingDays) -> &str| {
            days.and_then(|days| labels::in_days(day(days), today()))
        };
        let rows = [
            (labels::FORGOT, day(|days| &days.forgot)),
            (labels::WITH_EFFORT, day(|days| &days.with_effort)),
            (labels::EASILY, day(|days| &days.easily)),
        ];
        let rows = rows.into_iter().enumerate().map(|(place, (text, day))| {
            let item = item.item.clone();
            rating_row(place, text, day, cx).on_click(
                cx.listener(move |page, _, window, cx| page.pick(&item, place, window, cx)),
            )
        });
        div()
            .debug_selector(|| "practice-ratings".to_string())
            .flex()
            .flex_col()
            .gap(px(4.))
            .children(rows)
            .into_any_element()
    }

    fn choices(
        &self,
        item: &PracticeItem,
        choices: &[String],
        cx: &Context<PracticePage>,
    ) -> AnyElement {
        let rows = choices.iter().enumerate().map(|(place, text)| {
            let item = item.item.clone();
            let id = ElementId::from(("practice-choice", place));
            choice_row(visible(text), ChoiceLook::Open, cx)
                .id(id)
                .button_named(visible(text))
                .debug_selector(move || format!("practice-choice-{}", place + 1))
                .cursor_pointer()
                .hover(|row| row.bg(hsla(cx.palette().fill)))
                .on_click(
                    cx.listener(move |page, _, window, cx| page.pick(&item, place, window, cx)),
                )
        });
        div()
            .flex()
            .flex_col()
            .gap(px(4.))
            .children(rows)
            .into_any_element()
    }

    fn check_button(
        &self,
        item: &PracticeItem,
        open: &Open,
        cx: &Context<PracticePage>,
    ) -> AnyElement {
        let (text, kind) = if open.is_sending {
            (labels::CHECKING, ButtonKind::Waiting)
        } else {
            (labels::CHECK, ButtonKind::Primary)
        };
        let checked = item.item.clone();
        let check = button(id_of("check", item), text, kind, cx)
            .debug_selector(|| "practice-check".to_string())
            .on_click(cx.listener(move |page, _, window, cx| page.check(&checked, window, cx)));
        div().flex().child(check).into_any_element()
    }

    pub(super) fn compare_it_yourself(
        &self,
        item: &PracticeItem,
        compared: &Answered,
        cx: &Context<PracticePage>,
    ) -> Vec<AnyElement> {
        let result = &compared.result;
        let mut body = what_you_wrote(item, &compared.reply, cx);
        match &result.right {
            Some(RightAnswer::Gap { text }) => {
                body.push(small_gray(labels::THE_CODE_SAYS, cx).into_any_element());
                body.push(code_box(&visible_lines(text), cx).into_any_element());
            }
            _ => {
                let hint = small_gray(labels::COMPARE_IT_YOURSELF, cx);
                body.push(hint.into_any_element());
                body.push(match (&result.diff, item.has_changed) {
                    (Some(diff), true) => diff_box(diff, cx).into_any_element(),
                    _ => text_under(&result.answer, cx).into_any_element(),
                });
            }
        }
        let days = match &result.verdict {
            Verdict::RateYourself { days } => days.as_ref(),
            _ => None,
        };
        body.push(self.ratings(item, days, cx));
        body
    }
}

pub(super) fn done_body(
    item: &PracticeItem,
    answered: &Answered,
    cx: &Context<PracticePage>,
) -> Vec<AnyElement> {
    let result = &answered.result;
    let mut body = match (&answered.reply, &item.asks) {
        (PracticeReply::Choice { choice }, Asks::Choice { choices }) => {
            let mut body = shown_above(item, cx);
            body.push(answered_choices(choices, *choice, result, cx));
            body
        }
        (PracticeReply::Order { lines }, _) => {
            vec![super::lines::answered_lines(lines, result, cx)]
        }
        (_, Asks::Rating { back, .. }) => {
            return vec![back_of(back, cx)];
        }
        (reply, _) => what_you_wrote(item, reply, cx),
    };
    if let Some(tried) = &result.tried {
        body.extend(what_the_test_said(tried, cx));
        return body;
    }
    let is_checked = matches!(
        answered.reply,
        PracticeReply::Words { .. } | PracticeReply::Gap { .. }
    );
    match &result.verdict {
        Verdict::Right if is_checked => {
            body.push(right_box(labels::RIGHT, cx).into_any_element());
        }
        Verdict::Close { gap } => body.push(one_gap_box(gap, cx).into_any_element()),
        Verdict::Wrong { gap } if is_checked => {
            body.push(wrong_box(labels::WRONG, gap.as_deref(), cx).into_any_element());
        }
        _ => {}
    }
    let you_said_it =
        is_checked && matches!(result.verdict, Verdict::Right | Verdict::Close { .. });
    let shows_the_answer = you_said_it || matches!(result.right, Some(RightAnswer::Choice { .. }));
    match (&result.diff, item.has_changed) {
        (Some(diff), true) => body.push(diff_box(diff, cx).into_any_element()),
        (Some(fix), false) => {
            if !shows_the_answer {
                body.push(text_under(&result.answer, cx).into_any_element());
            }
            body.extend(the_fix(fix, cx));
        }
        (None, _) if you_said_it => {}
        (None, _) => body.push(text_under(&result.answer, cx).into_any_element()),
    }
    body
}

pub(super) fn trouble(card: &Card, cx: &Context<PracticePage>) -> Option<Div> {
    let Stage::Open(open) = &card.stage else {
        return None;
    };
    let text = open.trouble.clone()?;
    Some(
        div()
            .debug_selector(|| "practice-trouble".to_string())
            .text_role(TextRole::Detail, cx)
            .text_color(hsla(cx.palette().error))
            .child(text),
    )
}

fn the_fix(fix: &str, cx: &Context<PracticePage>) -> [AnyElement; 2] {
    let named = fix
        .split_once('\n')
        .filter(|(first, _)| !first.starts_with(['+', '-', ' ']));
    let (title, diff) = match named {
        Some((file, diff)) => (labels::the_fix_in(&visible(file)), diff),
        None => (labels::THE_FIX.to_string(), fix),
    };
    [
        small_gray(title, cx).into_any_element(),
        diff_box(diff, cx).into_any_element(),
    ]
}

fn back_of(back: &str, cx: &Context<PracticePage>) -> AnyElement {
    let palette = cx.palette();
    div()
        .flex()
        .items_center()
        .min_h(px(92.))
        .px(px(13.))
        .py(px(10.))
        .rounded(px(8.))
        .border_1()
        .border_color(hsla(palette.ice_strong))
        .bg(hsla(palette.ice))
        .text_role(TextRole::Body, cx)
        .text_color(hsla(palette.text))
        .child(div().min_w_0().child(visible_lines(back)))
        .into_any_element()
}

fn answered_choices(
    choices: &[String],
    yours: usize,
    result: &PracticeAnswerResult,
    cx: &Context<PracticePage>,
) -> AnyElement {
    let right = match result.right {
        Some(RightAnswer::Choice { choice }) => Some(choice),
        _ => None,
    };
    let rows = choices.iter().enumerate().filter_map(|(place, text)| {
        let look = if Some(place) == right {
            ChoiceLook::Right
        } else if place == yours {
            ChoiceLook::Wrong
        } else {
            return None;
        };
        Some(choice_row(visible(text), look, cx))
    });
    div()
        .debug_selector(|| "practice-answered".to_string())
        .flex()
        .flex_col()
        .gap(px(4.))
        .children(rows)
        .into_any_element()
}

fn shown_above(item: &PracticeItem, cx: &Context<PracticePage>) -> Vec<AnyElement> {
    let mut shown = Vec::new();
    if let Some(error) = &item.error {
        shown.push(error_box(error, cx).into_any_element());
    }
    let is_a_gap = matches!(item.asks, Asks::Gap { .. });
    if let Some(code) = item.code.as_ref().filter(|_| !is_a_gap) {
        let is_a_change = item.format == tako_protocol::practice::Format::BreakIt;
        shown.push(if is_a_change {
            diff_box(code, cx).into_any_element()
        } else {
            code_box(&visible_lines(code), cx).into_any_element()
        });
    }
    shown
}

fn what_you_wrote(
    item: &PracticeItem,
    reply: &PracticeReply,
    cx: &Context<PracticePage>,
) -> Vec<AnyElement> {
    let mut shown = match reply {
        PracticeReply::Gap { .. } => Vec::new(),
        _ => shown_above(item, cx),
    };
    match reply {
        PracticeReply::Words { text } => shown.push(
            words_box(false, cx)
                .text_role(TextRole::Body, cx)
                .text_color(hsla(cx.palette().text))
                .child(visible_lines(text))
                .into_any_element(),
        ),
        PracticeReply::Gap { text, .. } => {
            let code = item.code.as_deref().unwrap_or_default();
            let code = code.replacen(GAP_IN_THE_CODE, text, 1);
            shown.push(code_box(&visible_lines(&code), cx).into_any_element());
        }
        _ => {}
    }
    shown
}

fn words_box(is_focused: bool, cx: &Context<PracticePage>) -> Div {
    let palette = cx.palette();
    let border = if is_focused {
        palette.active
    } else {
        palette.border_strong
    };
    div()
        .debug_selector(|| "practice-words".to_string())
        .min_h(px(58.))
        .px(px(10.))
        .py(px(9.))
        .rounded(px(7.))
        .border_1()
        .border_color(hsla(border))
        .bg(hsla(palette.background))
}

fn field_in(field: Textarea, cx: &Context<PracticePage>) -> Div {
    div()
        .mx(-Size::Medium.input_px())
        .my(-Size::Medium.input_py())
        .text_color(hsla(cx.palette().text))
        .child(field)
}

fn code_with_a_field(
    code: &str,
    field: Input,
    is_focused: bool,
    cx: &Context<PracticePage>,
) -> AnyElement {
    let palette = cx.palette();
    let border = if is_focused {
        palette.active
    } else {
        palette.border_strong
    };
    let mut field = Some(field);
    let rows = code.lines().map(|line| {
        let parts = line.split_once(GAP_IN_THE_CODE);
        let Some(((before, after), field)) = parts.zip(field.take_if(|_| parts.is_some())) else {
            return div().child(visible(line));
        };
        let field = div()
            .debug_selector(|| "practice-gap".to_string())
            .flex()
            .items_center()
            .h(px(CODE_LINE + 2.))
            .flex_1()
            .min_w(px(60.))
            .px(px(5.))
            .rounded(px(4.))
            .border_1()
            .border_color(hsla(border))
            .bg(hsla(palette.background))
            .child(field);
        div()
            .flex()
            .items_center()
            .child(div().flex_none().child(visible(before)))
            .child(field)
            .child(div().flex_none().child(visible(after)))
    });
    code_box("", cx).children(rows).into_any_element()
}

pub(super) fn comes_back(card: &Card, cx: &Context<PracticePage>) -> Option<Div> {
    let Stage::Done(answered) = &card.stage else {
        return None;
    };
    let text = match answered.result.comes_back.as_deref() {
        Some(day) => labels::comes_back(day, today())?,
        None => labels::IS_OVER.to_string(),
    };
    Some(small_gray(text, cx).debug_selector(|| "comes-back".to_string()))
}
