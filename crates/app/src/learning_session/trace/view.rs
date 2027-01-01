use gpui::{
    AnyElement, App, Bounds, Context, Div, InteractiveElement, IntoElement, ParentElement, Pixels,
    Render, SharedString, StatefulInteractiveElement, Styled, Window, div, px,
};
use gpui_component::{ElementExt, Icon};
use gpui_kit_assets::IconName;
use tako_protocol::task::Task as TakoTask;
use tako_protocol::trace::{Hop, Trace, TraceNow, TraceReply};
use tako_terminal::visible;

use super::{KEY_CONTEXT, TraceCard};
use crate::labels::learning_session::GO_ON;
use crate::labels::trace::{self as labels, Room};
use crate::learning_session::row::{Ground, framed, row, says, small, title, trouble};
use crate::parts::button::{ButtonKind, button};
use crate::parts::link::link;
use crate::parts::repo_badge::{BadgeSize, repo_badge};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const NARROW: Pixels = px(480.);
const ROW: f32 = 36.;
const CORNERS: f32 = 9.;
const NAMES: f32 = 104.;

impl TraceCard {
    fn room_for_text(&self) -> Room {
        match self.room {
            Some(room) if room < NARROW => Room::Narrow,
            _ => Room::Wide,
        }
    }

    fn hops(&self, own: &Trace, cx: &Context<TraceCard>) -> Div {
        let room = self.room_for_text();
        let found = own.hops.iter().enumerate();
        let found = found.map(|(place, hop)| found_hop(place, hop, own, room, cx));
        let open = match &own.now {
            TraceNow::Asks { question, hint, .. } => {
                Some(self.open_hop(question, hint.is_some(), own.hops.is_empty(), cx))
            }
            TraceNow::Ended | TraceNow::Over => None,
        };
        let palette = cx.palette();
        div()
            .debug_selector(|| "hops".to_string())
            .rounded(px(CORNERS))
            .border_1()
            .border_color(hsla(palette.border))
            .bg(hsla(palette.raised))
            .overflow_hidden()
            .children(found)
            .children(open)
    }

    fn open_hop(
        &self,
        question: &str,
        has_a_hint: bool,
        is_first: bool,
        cx: &Context<TraceCard>,
    ) -> Div {
        let palette = cx.palette();
        let hint = (!has_a_hint).then(|| {
            link("trace-hint", labels::HINT, cx)
                .text_role(TextRole::Detail, cx)
                .on_click(cx.listener(|card, _, _, cx| card.answers(TraceReply::Hint, cx)))
        });
        let show_me = link("trace-show-me", labels::SHOW_ME, cx)
            .text_role(TextRole::Detail, cx)
            .on_click(cx.listener(|card, _, _, cx| card.answers(TraceReply::ShowMe, cx)));
        let mark = div()
            .text_role(TextRole::Label, cx)
            .text_color(hsla(palette.tako_blue_text))
            .child("?");
        one_row(is_first, mark, cx)
            .debug_selector(|| "next-hop".to_string())
            .bg(hsla(palette.ice))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_role(TextRole::Label, cx)
                    .text_color(hsla(palette.tako_blue_text))
                    .child(labels::next_hop(question, self.room_for_text())),
            )
            .child(
                div()
                    .flex()
                    .flex_none()
                    .gap(px(14.))
                    .children(hint)
                    .child(show_me),
            )
    }

    fn asks_you(&self, own: &Trace, cx: &Context<TraceCard>) -> Vec<AnyElement> {
        let TraceNow::Asks { hint, not_in, .. } = &own.now else {
            return Vec::new();
        };
        let missed = not_in.and_then(|file| own.files.get(file)).map(|file| {
            let text = labels::not_in(file, hint.is_some());
            note([text], cx)
                .debug_selector(|| "not-in-this-file".to_string())
                .into_any_element()
        });
        let hint = hint.as_ref().map(|hint| {
            framed(Ground::Ice, cx)
                .debug_selector(|| "the-hint".to_string())
                .rounded(px(CORNERS))
                .flex()
                .gap(px(11.))
                .px(px(13.))
                .py(px(9.))
                .child(
                    title(labels::HINT, cx)
                        .flex_none()
                        .text_color(hsla(cx.palette().tako_blue_text)),
                )
                .child(says(visible(hint), cx).min_w_0())
                .into_any_element()
        });
        let about = own.about_your_guess.as_ref().map(|about| {
            let lines = [labels::may_be_off(about), labels::KEEP_GOING.to_string()];
            note(lines, cx)
                .debug_selector(|| "about-your-guess".to_string())
                .into_any_element()
        });
        [missed, hint, about].into_iter().flatten().collect()
    }

    fn the_end(&self, task: &TakoTask, own: &Trace, cx: &Context<TraceCard>) -> Vec<AnyElement> {
        let guess = task.guess.as_ref().and_then(labels::first_guess);
        let guess = guess
            .map(|(said, _)| labels::your_guess_was(&said, own.about_your_guess.as_deref()))
            .map(|text| small(text, cx).mt(px(4.)));
        let text = div()
            .child(title(labels::you_found(own), cx))
            .children(guess)
            .children(self.trouble(cx));
        let end = row(Ground::Plain, text, vec![self.go_on_button(cx)], cx)
            .min_h(px(60.))
            .debug_selector(|| "trace-ended".to_string());
        let after = own.first_change.as_ref().map(|change| {
            framed(Ground::Gray, cx)
                .debug_selector(|| "after-the-trace".to_string())
                .rounded(px(CORNERS))
                .px(px(14.))
                .py(px(12.))
                .child(title(labels::AFTER_THE_TRACE, cx))
                .child(small(labels::then_a_change(change), cx).mt(px(6.)))
                .into_any_element()
        });
        std::iter::once(end.into_any_element())
            .chain(after)
            .collect()
    }

    fn no_path(&self, cx: &Context<TraceCard>) -> Vec<AnyElement> {
        let text = div()
            .child(says(labels::NO_PATH, cx))
            .children(self.trouble(cx));
        let line = row(Ground::Ice, text, vec![self.go_on_button(cx)], cx)
            .debug_selector(|| "no-path".to_string());
        vec![
            line.into_any_element(),
            small(labels::YOU_STILL_GET, cx).into_any_element(),
        ]
    }

    fn go_on_button(&self, cx: &Context<TraceCard>) -> AnyElement {
        let is_sending = self.asked.as_ref().is_some_and(|own| own.is_sending);
        let kind = if is_sending {
            ButtonKind::Waiting
        } else {
            ButtonKind::Primary
        };
        button("trace-go-on", GO_ON, kind, cx)
            .debug_selector(|| "trace-go-on".to_string())
            .track_focus(&self.go_on)
            .on_click(cx.listener(|card, _, _, cx| card.answers(TraceReply::GoOn, cx)))
            .into_any_element()
    }

    fn trouble(&self, cx: &App) -> Option<Div> {
        trouble(self.asked.as_ref()?.trouble.as_ref(), cx)
    }

    fn measured(&self, card: Div, cx: &Context<TraceCard>) -> impl IntoElement + use<> {
        let known = self.room;
        let this = cx.weak_entity();
        card.on_prepaint(move |bounds: Bounds<Pixels>, window, cx| {
            let room = Some(bounds.size.width);
            if known != room {
                window.defer(cx, move |_, cx| {
                    this.update(cx, |this, cx| {
                        this.room = room;
                        cx.notify();
                    })
                    .ok();
                });
            }
        })
    }
}

fn goal(task: &TakoTask, cx: &App) -> Div {
    let own = task.learning.as_ref();
    let guess = task.guess.as_ref().and_then(labels::first_guess);
    let guess = guess.map(|(said, sure)| labels::guessed(&said, &sure));
    let score = own.and_then(|own| own.pretest_score).map(labels::score);
    let rows = [
        (labels::YOUR_GOAL, Some(visible(task.prompt.trim()))),
        (labels::FIRST_GUESS, guess),
        (labels::PRETEST, score),
    ];
    let rows = rows.into_iter().filter_map(|(name, text)| {
        Some(
            div()
                .flex()
                .child(
                    div()
                        .flex_none()
                        .w(px(NAMES))
                        .text_role(TextRole::Body, cx)
                        .text_color(hsla(cx.palette().muted))
                        .child(name),
                )
                .child(says(text?, cx).flex_1().min_w_0().line_clamp(2)),
        )
    });
    framed(Ground::Gray, cx)
        .debug_selector(|| "trace-goal".to_string())
        .rounded(px(10.))
        .flex()
        .flex_col()
        .gap(px(8.))
        .px(px(15.))
        .py(px(12.))
        .children(rows)
}

fn found_hop(place: usize, hop: &Hop, own: &Trace, room: Room, cx: &App) -> Div {
    let palette = cx.palette();
    let mark = if hop.how.is_yours() {
        Icon::new(IconName::Check)
            .size(px(13.))
            .text_color(hsla(palette.success))
            .into_any_element()
    } else {
        div()
            .text_role(TextRole::Body, cx)
            .text_color(hsla(palette.muted))
            .child("–")
            .into_any_element()
    };
    let file = own.files.get(hop.file);
    let text = file.map_or_else(|| visible(&hop.name), |file| labels::hop(hop, file, room));
    let how = (room == Room::Wide).then(|| {
        div()
            .flex_none()
            .text_role(TextRole::Detail, cx)
            .text_color(hsla(palette.muted))
            .child(labels::how_found(hop.how))
    });
    one_row(place == 0, mark, cx)
        .debug_selector(move || format!("hop-{}", place + 1))
        .children(file.map(|file| repo_badge(&file.repo.0, BadgeSize::Medium, cx)))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_role(TextRole::Mono, cx)
                .text_color(hsla(palette.text))
                .child(text),
        )
        .children(how)
}

fn one_row(is_first: bool, mark: impl IntoElement, cx: &App) -> Div {
    let row = div()
        .flex()
        .items_center()
        .gap(px(8.))
        .min_h(px(ROW))
        .px(px(15.))
        .py(px(6.))
        .child(
            div()
                .flex()
                .flex_none()
                .justify_center()
                .w(px(15.))
                .child(mark),
        );
    if is_first {
        row
    } else {
        row.border_t_1().border_color(hsla(cx.palette().border))
    }
}

fn note<const LINES: usize>(lines: [String; LINES], cx: &App) -> Div {
    let palette = cx.palette();
    let lines = lines.map(|line| div().child(SharedString::from(line)));
    div()
        .flex()
        .flex_col()
        .gap(px(2.))
        .px(px(13.))
        .py(px(9.))
        .rounded(px(CORNERS))
        .border_1()
        .border_color(hsla(palette.soon_border.mix(palette.soon_box, 0.5)))
        .bg(hsla(palette.soon_box))
        .text_role(TextRole::Body, cx)
        .text_color(hsla(palette.soon))
        .children(lines)
}

impl Render for TraceCard {
    fn render(&mut self, _: &mut Window, cx: &mut Context<TraceCard>) -> impl IntoElement {
        let Some(task) = self.task(cx).cloned() else {
            return div().into_any_element();
        };
        let column = div().flex().flex_col().gap(px(12.));
        let Some(own) = task.trace() else {
            return column.children(self.no_path(cx)).into_any_element();
        };
        let is_asked = own.asks();
        let follow = div()
            .flex()
            .flex_col()
            .gap(px(3.))
            .mt(px(4.))
            .child(says(visible(&own.follow), cx))
            .children(is_asked.then(|| says(labels::FIND_EACH_HOP, cx)));
        let below = if is_asked {
            self.asks_you(own, cx)
        } else {
            self.the_end(&task, own, cx)
        };
        let trouble = self.trouble(cx).filter(|_| is_asked);
        let card = column
            .key_context(KEY_CONTEXT)
            .debug_selector(|| "trace-card".to_string())
            .child(goal(&task, cx))
            .child(follow)
            .child(self.hops(own, cx))
            .children(below)
            .children(trouble);
        self.measured(card, cx).into_any_element()
    }
}
