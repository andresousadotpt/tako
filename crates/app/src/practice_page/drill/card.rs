use std::time::Duration;

use gpui::{
    AnyElement, Context, Div, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, px,
};
use gpui_component::Icon;
use gpui_kit_assets::IconName;
use tako_protocol::practice::{PracticeReply, Tried, Verdict};
use tako_terminal::visible;

use super::clock::Clock;
use crate::labels::practice as labels;
use crate::parts::button::{NamedButton, is_a_stop_for_tab};
use crate::practice_page::card::{SHORTEST_CARD, comes_back, id_of};
use crate::practice_page::{Answered, Card, ClosePopover, KEY_CONTEXT, PracticePage, Stage};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const CLOCK: f32 = 40.;

impl PracticePage {
    pub(in crate::practice_page) fn drill_card(
        &self,
        card: &Card,
        cx: &Context<PracticePage>,
    ) -> AnyElement {
        let palette = cx.palette();
        let ring = hsla(palette.active);
        let id = id_of("practice", &card.item);
        let selector = id.to_string();
        let question = visible(&card.item.question);
        let (title, _) = labels::title_and_ask(&question);
        let clock = self.drills.started.get(&card.item.item);
        let clock = clock.map(|drill| drill.clock).unwrap_or_default();
        let body = match &card.stage {
            Stage::Open(open) => self.drill_to_open(card, clock, open.trouble.as_deref(), cx),
            Stage::Done(answered) => {
                let spent = clock.spent(cx.background_executor().now());
                vec![how_it_went(answered, spent, cx)]
            }
            Stage::Aside(_) => Vec::new(),
        };
        let back = comes_back(card, cx).map(|text| text.text_color(hsla(palette.log_muted)));
        div()
            .id(id)
            .debug_selector(move || selector)
            .key_context(KEY_CONTEXT)
            .track_focus(&card.focus)
            .on_action(cx.listener(|page, _: &ClosePopover, _, cx| page.close_popovers(cx)))
            .flex()
            .flex_col()
            .min_w_0()
            .min_h(px(SHORTEST_CARD))
            .p(px(15.))
            .gap(px(10.))
            .rounded(px(12.))
            .border_1()
            .border_color(hsla(palette.band))
            .bg(hsla(palette.band))
            .focus_visible(move |style| style.border_color(ring))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(5.))
                    .child(
                        div()
                            .text_role(TextRole::Section, cx)
                            .text_color(hsla(palette.band_blue))
                            .child(labels::heading(&card.item)),
                    )
                    .child(
                        div()
                            .text_role(TextRole::Label, cx)
                            .text_color(hsla(palette.band_text))
                            .child(format!("{title}.")),
                    ),
            )
            .children(body)
            .children(matches!(card.stage, Stage::Done(_)).then(|| div().flex_1()))
            .children(back)
            .child(self.footer(card, cx).text_color(hsla(palette.log_muted)))
            .into_any_element()
    }

    fn drill_to_open(
        &self,
        card: &Card,
        clock: Clock,
        trouble: Option<&str>,
        cx: &Context<PracticePage>,
    ) -> Vec<AnyElement> {
        let palette = cx.palette();
        let left = clock.left(cx.background_executor().now());
        let (under, action) = if clock.has_started() {
            (labels::YOUR_CODE_IS_STILL_THERE, labels::GO_ON)
        } else {
            (
                labels::THE_CLOCK_STARTS_IN_THE_EDITOR,
                labels::OPEN_THE_EDITOR,
            )
        };
        let color = if left.is_zero() {
            palette.band_soon
        } else {
            palette.band_text
        };
        let big_clock = div()
            .debug_selector(|| "drill-card-clock".to_string())
            .flex()
            .flex_col()
            .flex_1()
            .items_center()
            .justify_center()
            .gap(px(6.))
            .child(
                div()
                    .text_role(TextRole::Mono, cx)
                    .text_size(px(CLOCK))
                    .line_height(px(CLOCK + 8.))
                    .text_color(hsla(color))
                    .child(labels::time_left(left)),
            )
            .child(quiet(under, cx));
        let trouble = trouble.map(|text| {
            quiet(text, cx)
                .debug_selector(|| "practice-trouble".to_string())
                .text_color(hsla(palette.band_soon))
        });
        let item = card.item.item.clone();
        let ring = hsla(palette.active);
        let hover = hsla(palette.log_track);
        let open = is_a_stop_for_tab(div().id(id_of("open-the-editor", &card.item)))
            .button_named(action)
            .debug_selector(|| "open-the-editor".to_string())
            .flex()
            .flex_none()
            .items_center()
            .justify_center()
            .h(px(29.))
            .mb(px(24.))
            .rounded(px(6.))
            .border_1()
            .border_color(hsla(palette.band_control))
            .bg(hsla(palette.band_control))
            .cursor_pointer()
            .hover(move |style| style.bg(hover))
            .focus_visible(move |style| style.border_color(ring))
            .text_role(TextRole::Button, cx)
            .text_color(hsla(palette.band_text))
            .on_click(
                cx.listener(move |page, _, window, cx| page.open_the_editor(&item, window, cx)),
            )
            .child(action);
        let mut shown = vec![big_clock.into_any_element()];
        shown.extend(trouble.map(IntoElement::into_any_element));
        shown.push(open.into_any_element());
        shown
    }
}

fn how_it_went(answered: &Answered, spent: Duration, cx: &Context<PracticePage>) -> AnyElement {
    let result = &answered.result;
    let took = quiet(&labels::you_took(spent), cx);
    let verdict = match (&answered.reply, &result.tried, &result.verdict) {
        (PracticeReply::ShowCode, ..) => {
            return quiet(labels::YOU_LOOKED, cx)
                .debug_selector(|| "drill-looked".to_string())
                .into_any_element();
        }
        (_, Some(Tried::Passed { .. }), _) => labels::THE_TEST_PASSED,
        (_, _, Verdict::Right | Verdict::Close { .. }) => labels::RIGHT,
        _ => return took.into_any_element(),
    };
    let palette = cx.palette();
    let check = Icon::new(IconName::Check)
        .size(px(13.))
        .text_color(hsla(palette.band_success));
    let passed = div()
        .debug_selector(|| "drill-passed".to_string())
        .flex()
        .items_center()
        .gap(px(8.))
        .h(px(34.))
        .px(px(10.))
        .rounded(px(7.))
        .bg(hsla(palette.band_control))
        .text_role(TextRole::Label, cx)
        .text_color(hsla(palette.band_text))
        .child(check)
        .child(verdict);
    div()
        .flex()
        .flex_col()
        .gap(px(12.))
        .pt(px(8.))
        .child(passed)
        .child(took)
        .into_any_element()
}

fn quiet(text: &str, cx: &Context<PracticePage>) -> Div {
    div()
        .text_role(TextRole::Detail, cx)
        .text_color(hsla(cx.palette().log_muted))
        .child(text.to_string())
}
