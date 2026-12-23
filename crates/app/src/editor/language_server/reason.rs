use gpui::{
    Anchor, AnyElement, App, Bounds, Context, InteractiveElement, IntoElement, ParentElement,
    Pixels, SharedString, Window, anchored, deferred, point, px,
};
use tako_protocol::language_server::ServerState;

use super::labels;
use crate::editor::open_files::FileKey;
use crate::editor::view::EditorView;
use crate::parts::reason_card::{TEXT_STARTS_AT, reason_card};

const UNDER_THE_LINE: Pixels = px(3.);
const OVER_THE_LINE: Pixels = px(5.);
const PRIORITY: usize = 150;
const TALLEST: Pixels = px(60.);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Above,
    Below,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WhyNot {
    NoServerAnswers,
    NoAnswer,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AskedFor {
    Completion,
    Signature,
}

impl AskedFor {
    fn keys(self) -> &'static str {
        match self {
            AskedFor::Completion => labels::COMPLETION_KEYS,
            AskedFor::Signature => labels::SIGNATURE_KEYS,
        }
    }

    fn side(self) -> Side {
        match self {
            AskedFor::Completion => Side::Below,
            AskedFor::Signature => Side::Above,
        }
    }
}

pub struct Reason {
    text: SharedString,
    detail: Option<SharedString>,
    side: Side,
}

pub struct ShownReason {
    reason: Reason,
    file: FileKey,
    starts_at: usize,
    caret: usize,
}

impl Reason {
    pub fn new(text: impl Into<SharedString>, asked_for: AskedFor) -> Reason {
        Reason {
            text: text.into(),
            detail: None,
            side: asked_for.side(),
        }
    }
}

impl EditorView {
    pub(super) fn say_why_not(
        &mut self,
        why: WhyNot,
        asked_for: AskedFor,
        starts_at: usize,
        cx: &mut Context<EditorView>,
    ) {
        let server = self.shown_server(cx);
        let reason = match (why, server.map(|server| (server.language, server.state))) {
            (_, None) => Reason::new(labels::NO_SERVER_RUNS, asked_for),
            (_, Some((language, ServerState::Starting))) => Reason {
                detail: Some(labels::press_again(asked_for.keys()).into()),
                ..Reason::new(labels::reads_the_repo(language), asked_for)
            },
            (WhyNot::NoServerAnswers, Some(_)) => Reason::new(labels::NO_SERVER_RUNS, asked_for),
            (WhyNot::NoAnswer, Some((language, state))) => {
                let has_stopped = state != ServerState::Running;
                Reason::new(labels::why_no_answer(language, has_stopped), asked_for)
            }
        };
        self.show_the_reason(reason, starts_at, cx);
    }

    pub(super) fn show_the_reason(
        &mut self,
        reason: Reason,
        starts_at: usize,
        cx: &mut Context<EditorView>,
    ) {
        let Some(file) = self.shown_file() else {
            return;
        };
        self.language.reason = Some(ShownReason {
            reason,
            file: file.key.clone(),
            starts_at,
            caret: file.text.read(cx).cursor(),
        });
        cx.notify();
    }

    pub(super) fn close_the_reason_you_left(&mut self, cx: &App) {
        let is_here = self.language.reason.as_ref().is_none_or(|shown| {
            self.shown_file().is_some_and(|file| {
                file.key == shown.file && file.text.read(cx).cursor() == shown.caret
            })
        });
        if !is_here {
            self.language.reason = None;
        }
    }

    pub(in crate::editor) fn render_reason(
        &self,
        window: &Window,
        cx: &Context<EditorView>,
    ) -> Option<AnyElement> {
        let shown = self.language.reason.as_ref()?;
        let file = self.shown_file().filter(|file| file.key == shown.file)?;
        let range = shown.starts_at..shown.starts_at;
        let line = file.text.read(cx).range_to_bounds(&range)?;
        let reason = &shown.reason;
        let area = file.text.read(cx).input_bounds();
        let has_room_above = line.top() - TALLEST >= area.top();
        let has_room_below = line.bottom() + TALLEST <= window.viewport_size().height;
        let side = match reason.side {
            Side::Above if !has_room_above => Side::Below,
            Side::Below if !has_room_below => Side::Above,
            side => side,
        };
        let card = reason_card(reason.text.clone(), reason.detail.clone(), cx)
            .debug_selector(|| "editor-reason".to_string())
            .occlude();
        Some(at_the_line(line, side, card))
    }

    #[cfg(test)]
    pub fn reason_text(&self) -> Option<String> {
        let reason = &self.language.reason.as_ref()?.reason;
        let detail = reason.detail.iter().map(|detail| format!("\n{detail}"));
        Some(detail.fold(reason.text.to_string(), |text, detail| text + &detail))
    }
}

pub(super) fn at_the_line(text: Bounds<Pixels>, side: Side, card: impl IntoElement) -> AnyElement {
    let left = text.left() - px(TEXT_STARTS_AT);
    let (anchor, corner) = match side {
        Side::Above => (Anchor::BottomLeft, point(left, text.top() - OVER_THE_LINE)),
        Side::Below => (Anchor::TopLeft, point(left, text.bottom() + UNDER_THE_LINE)),
    };
    let card = anchored()
        .position(corner)
        .anchor(anchor)
        .snap_to_window_with_margin(px(8.))
        .child(card);
    deferred(card).with_priority(PRIORITY).into_any_element()
}
