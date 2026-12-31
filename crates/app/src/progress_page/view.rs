use gpui::{
    AnyElement, Context, Div, InteractiveElement, IntoElement, ParentElement, Render,
    StatefulInteractiveElement, Styled, Window, div, px,
};
use tako_terminal::visible;

use super::{Part, ProgressPage, today};
use crate::labels::progress as labels;
use crate::parts::button::{ButtonKind, button};
use crate::sidebar;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const PADDING: f32 = 32.;
const WIDE: f32 = 1040.;
const BETWEEN_THE_PARTS: f32 = 24.;
const LEDGER_SHARE: f32 = 540. / (540. + 552.);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Room {
    Wide,
    Narrow,
}

impl Room {
    fn of(width: f32) -> Room {
        if width >= WIDE {
            Room::Wide
        } else {
            Room::Narrow
        }
    }
}

impl Render for ProgressPage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<ProgressPage>) -> impl IntoElement {
        let width = f32::from(window.viewport_size().width) - sidebar::WIDTH - 2. * PADDING;
        let room = Room::of(width);
        div()
            .id("progress-page")
            .debug_selector(|| "progress-page".to_string())
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_y_scroll()
            .pt(px(28.))
            .px(px(PADDING))
            .pb(px(PADDING))
            .child(self.head(cx))
            .children(self.numbers_or_why_not(room, cx))
            .child(self.ledger_and_pet(room, cx))
    }
}

impl ProgressPage {
    fn head(&self, cx: &Context<ProgressPage>) -> Div {
        let palette = cx.palette();
        let first_day = match &self.month {
            Part::Read(month) => month.first_day,
            Part::NotRead | Part::Failed(_) => today().first_of_month(),
        };
        div()
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(9.))
            .mb(px(20.))
            .child(
                div()
                    .text_role(TextRole::Title, cx)
                    .text_color(hsla(palette.text))
                    .child(labels::TITLE),
            )
            .child(
                div()
                    .text_role(TextRole::Body, cx)
                    .text_color(hsla(palette.muted))
                    .child(labels::so_far(first_day)),
            )
    }

    fn numbers_or_why_not(&self, room: Room, cx: &Context<ProgressPage>) -> Option<AnyElement> {
        match &self.month {
            Part::NotRead => None,
            Part::Read(month) => Some(super::numbers::numbers(month, room, cx).into_any_element()),
            Part::Failed(why) => {
                let again = cx.listener(|page, _, _, cx| page.count_the_month(cx));
                let again = button("count-again", labels::TRY_AGAIN, ButtonKind::Secondary, cx)
                    .debug_selector(|| "count-again".to_string())
                    .on_click(again);
                let card = failed(labels::CANT_COUNT, why, cx)
                    .debug_selector(|| "cant-count".to_string())
                    .child(again);
                Some(card.into_any_element())
            }
        }
    }

    fn ledger_and_pet(&self, room: Room, cx: &Context<ProgressPage>) -> Div {
        let pet = match &self.month {
            Part::Read(month) => Some(super::pet::card(month, cx)),
            Part::NotRead | Part::Failed(_) => None,
        };
        let ledger = self.ledger(cx);
        let parts = div().flex().flex_none().gap(px(BETWEEN_THE_PARTS));
        match room {
            Room::Wide => parts
                .mt(px(38.))
                .items_start()
                .child(ledger.w(gpui::relative(LEDGER_SHARE)).flex_none())
                .children(pet.map(|pet| pet.flex_1().min_w_0())),
            Room::Narrow => parts
                .mt(px(BETWEEN_THE_PARTS))
                .flex_col()
                .children(pet)
                .child(ledger),
        }
    }
}

pub(super) fn failed(title: &'static str, why: &str, cx: &Context<ProgressPage>) -> Div {
    let palette = cx.palette();
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(16.))
        .px(px(16.))
        .py(px(14.))
        .rounded(px(10.))
        .border_1()
        .border_color(hsla(palette.border))
        .bg(hsla(palette.background))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap(px(4.))
                .child(
                    div()
                        .text_role(TextRole::Label, cx)
                        .text_color(hsla(palette.error))
                        .child(title),
                )
                .child(
                    div()
                        .text_role(TextRole::Detail, cx)
                        .text_color(hsla(palette.muted))
                        .child(visible(why)),
                ),
        )
}
