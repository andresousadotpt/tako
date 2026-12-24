use gpui::{
    Anchor, AnyElement, Bounds, Context, IntoElement, ParentElement, Pixels, Point, Styled,
    anchored, canvas, deferred, point, px,
};

use crate::editor::view::EditorView;
use crate::parts::reason_card::TEXT_STARTS_AT;

const UNDER_THE_LINE: Pixels = px(3.);
const OVER_THE_LINE: Pixels = px(5.);
pub const FROM_THE_EDGE: Pixels = px(8.);
const PRIORITY: usize = 150;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Above,
    Below,
}

impl Side {
    pub fn room(self, line: Bounds<Pixels>, window_height: Pixels) -> Pixels {
        match self {
            Side::Above => line.top() - OVER_THE_LINE - FROM_THE_EDGE,
            Side::Below => window_height - FROM_THE_EDGE - line.bottom() - UNDER_THE_LINE,
        }
    }
}

pub fn left_edge(text: Bounds<Pixels>) -> Pixels {
    text.left() - px(TEXT_STARTS_AT)
}

pub fn at_the_line(text: Bounds<Pixels>, side: Side, card: impl IntoElement) -> AnyElement {
    at_the_line_from(left_edge(text), text, side, card)
}

pub fn at_the_line_from(
    left: Pixels,
    text: Bounds<Pixels>,
    side: Side,
    card: impl IntoElement,
) -> AnyElement {
    let (anchor, corner) = match side {
        Side::Above => (Anchor::BottomLeft, point(left, text.top() - OVER_THE_LINE)),
        Side::Below => (Anchor::TopLeft, point(left, text.bottom() + UNDER_THE_LINE)),
    };
    anchored()
        .position(corner)
        .anchor(anchor)
        .snap_to_window_with_margin(FROM_THE_EDGE)
        .child(card)
        .into_any_element()
}

impl EditorView {
    pub(in crate::editor) fn render_cards_at_the_line(
        &self,
        cx: &Context<EditorView>,
    ) -> impl IntoElement + use<> {
        let view = cx.entity();
        let cards_after_the_text_is_laid_out = canvas(
            move |_, window, cx| {
                let cards = view.update(cx, |view, cx| {
                    [
                        view.render_signature(window, cx),
                        view.render_names(window, cx),
                        view.render_reason(window, cx),
                        view.render_fixes(window, cx),
                        view.render_the_rename_field(window, cx),
                    ]
                });
                let mut cards: Vec<AnyElement> = cards.into_iter().flatten().collect();
                let whole_window = window.viewport_size().into();
                for card in &mut cards {
                    card.prepaint_as_root(Point::default(), whole_window, window, cx);
                }
                cards
            },
            |_, cards, window, cx| {
                for mut card in cards {
                    card.paint(window, cx);
                }
            },
        );
        deferred(cards_after_the_text_is_laid_out.absolute()).with_priority(PRIORITY)
    }
}
