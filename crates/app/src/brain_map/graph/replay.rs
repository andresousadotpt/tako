use std::collections::HashMap;
use std::time::Duration;

use gpui::prelude::FluentBuilder;
use gpui::{
    Context, Div, InteractiveElement, ParentElement, StatefulInteractiveElement, Styled, Task, div,
    px,
};
use jiff::Timestamp;
use jiff::civil::Date;
use jiff::tz::TimeZone;
use tako_protocol::learner::{Area, ReplayStep};

use super::super::BrainMap;
use super::super::view::sentence;
use super::Graph;
use super::layout::NodeId;
use crate::labels::brain_map as labels;
use crate::parts::button::text_button;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const ONE_STEP: Duration = Duration::from_millis(1_600);
const SHORTEST_STEP: Duration = Duration::from_millis(400);
const LONGEST_REPLAY: Duration = Duration::from_secs(30);
const DAYS: usize = 7;
const BOX: f32 = 60.;
pub(super) const STRIP: f32 = 118.;

pub(super) struct Replay {
    steps: Vec<ReplayStep>,
    at: Option<usize>,
    levels: HashMap<NodeId, u8>,
}

impl Replay {
    fn of(steps: Vec<ReplayStep>) -> Replay {
        let moved = steps.iter().rev().flat_map(|step| step.moved.iter().rev());
        let levels = moved.map(|change| (node_of(&change.area), change.before));
        Replay {
            levels: levels.collect(),
            steps,
            at: None,
        }
    }

    pub fn has_steps(&self) -> bool {
        !self.steps.is_empty()
    }

    pub fn step(&self) -> Option<&ReplayStep> {
        self.steps.get(self.at?)
    }

    pub fn day(&self) -> Option<Date> {
        day_of(&self.step()?.at)
    }

    pub fn level(&self, node: &NodeId) -> Option<u8> {
        self.levels.get(node).copied()
    }

    fn next(&mut self) -> bool {
        let next = self.at.map_or(0, |at| at + 1);
        let Some(step) = self.steps.get(next) else {
            return false;
        };
        for change in &step.moved {
            self.levels.insert(node_of(&change.area), change.after);
        }
        self.at = Some(next);
        true
    }

    fn pause(&self) -> Duration {
        let steps = u32::try_from(self.steps.len()).unwrap_or(u32::MAX).max(1);
        (LONGEST_REPLAY / steps).clamp(SHORTEST_STEP, ONE_STEP)
    }
}

fn node_of(area: &Area) -> NodeId {
    match area {
        Area::Code { repo, path } => NodeId::Code(repo.clone(), path.clone()),
        Area::Concept { name } => NodeId::Concept(name.clone()),
    }
}

fn day_of(at: &str) -> Option<Date> {
    let at: Timestamp = at.parse().ok()?;
    Some(at.to_zoned_datetime(TimeZone::system()).date())
}

pub(super) fn last_days(today: Date) -> [Date; DAYS] {
    std::array::from_fn(|day| {
        let ago = (DAYS - 1 - day) as i64;
        today
            .checked_sub(jiff::Span::new().days(ago))
            .unwrap_or(today)
    })
}

impl Graph {
    pub(super) fn level_of(&self, node: &NodeId, now: u8) -> u8 {
        let replayed = self.replay.as_ref().and_then(|replay| replay.level(node));
        replayed.unwrap_or(now)
    }

    pub(in super::super) fn stop_the_replay(&mut self) -> bool {
        self.replaying = Task::ready(());
        self.replay.take().is_some()
    }
}

impl BrainMap {
    pub(super) fn start_or_stop_the_replay(&mut self, cx: &mut Context<BrainMap>) {
        if self.graph.stop_the_replay() {
            cx.notify();
        } else {
            self.replay_the_week(cx);
        }
    }

    pub(super) fn replay_strip(&self, cx: &Context<BrainMap>) -> Option<Div> {
        let replay = self.graph.replay.as_ref()?;
        let days = last_days(
            Timestamp::now()
                .to_zoned_datetime(TimeZone::system())
                .date(),
        );
        let strip = div()
            .debug_selector(|| "replay".to_string())
            .flex()
            .flex_col()
            .flex_none()
            .mt(px(16.));
        Some(match replay.step() {
            Some(step) => {
                let day = replay.day().unwrap_or(days[0]).max(days[0]);
                strip
                    .child(self.what_moved(day, labels::what_moved(step), cx))
                    .child(bars(days, day, cx))
            }
            None if replay.has_steps() => strip,
            None => strip.child(nothing_changed(days[0], cx)),
        })
    }

    fn what_moved(&self, day: Date, says: String, cx: &Context<BrainMap>) -> Div {
        let palette = cx.palette();
        let stop = text_button(div().id("stop-the-replay"), labels::ESC_STOPS, cx)
            .debug_selector(|| "stop-the-replay".to_string())
            .flex_none()
            .text_role(TextRole::Small, cx)
            .text_color(hsla(palette.muted))
            .on_click(cx.listener(|page, _, _, cx| page.start_or_stop_the_replay(cx)))
            .child(labels::ESC_STOPS);
        div()
            .flex()
            .items_center()
            .gap(px(15.))
            .h(px(BOX))
            .px(px(16.))
            .rounded(px(8.))
            .border_1()
            .border_color(hsla(palette.ice_strong))
            .bg(hsla(palette.ice))
            .child(div().text_color(hsla(palette.tako_blue_text)).child("▸"))
            .child(
                two_lines(day.strftime("%A").to_string(), says, cx)
                    .flex_1()
                    .min_w_0(),
            )
            .child(stop)
    }

    fn replay_the_week(&mut self, cx: &mut Context<BrainMap>) {
        let reading = self
            .connection
            .update(cx, |connection, cx| connection.learner_replay(cx));
        self.graph.replaying = cx.spawn(async move |page, cx| {
            let Ok(read) = reading.await else { return };
            let replay = Replay::of(read.steps);
            let pause = replay.pause();
            page.update(cx, |page, cx| {
                page.graph.replay = Some(replay);
                cx.notify();
            })
            .ok();
            loop {
                let stepped = page.update(cx, |page, cx| {
                    cx.notify();
                    page.graph.replay.as_mut().is_some_and(Replay::next)
                });
                cx.background_executor().timer(pause).await;
                if !matches!(stepped, Ok(true)) {
                    break;
                }
            }
            page.update(cx, |page, cx| {
                if page.graph.replay.as_ref().is_some_and(Replay::has_steps) {
                    page.graph.replay = None;
                    cx.notify();
                }
            })
            .ok();
        });
    }
}

fn two_lines(title: String, says: String, cx: &Context<BrainMap>) -> Div {
    let palette = cx.palette();
    div()
        .flex()
        .flex_col()
        .gap(px(4.))
        .child(
            div()
                .text_role(TextRole::Label, cx)
                .text_color(hsla(palette.text))
                .child(title),
        )
        .child(
            sentence(says, cx)
                .truncate()
                .text_color(hsla(palette.muted)),
        )
}

fn nothing_changed(first: Date, cx: &Context<BrainMap>) -> Div {
    let palette = cx.palette();
    let says = labels::nothing_is_lost(&first.strftime("%A").to_string());
    two_lines(labels::NOTHING_CHANGED.to_string(), says, cx)
        .justify_center()
        .h(px(BOX))
        .px(px(16.))
        .rounded(px(8.))
        .border_1()
        .border_color(hsla(palette.border))
        .bg(hsla(palette.sidebar))
}

fn bars(days: [Date; DAYS], now: Date, cx: &Context<BrainMap>) -> Div {
    let palette = cx.palette();
    let bars = days.map(|day| {
        let fill = if day <= now {
            palette.tako_blue_text
        } else {
            palette.ice_strong
        };
        let role = if day == now {
            TextRole::Section
        } else {
            TextRole::Small
        };
        div()
            .flex()
            .flex_col()
            .flex_1()
            .gap(px(7.))
            .child(div().h(px(5.)).rounded(px(2.)).bg(hsla(fill)))
            .child(
                div()
                    .text_role(role, cx)
                    .text_color(hsla(palette.muted))
                    .when(day == now, |name| name.text_color(hsla(palette.text)))
                    .child(day.strftime("%a").to_string()),
            )
    });
    div().flex().gap(px(4.)).mt(px(16.)).children(bars)
}

#[cfg(test)]
mod tests {
    use tako_protocol::learner::{LevelChange, WhyItMoved};

    use super::*;

    fn step(before: u8, after: u8) -> ReplayStep {
        ReplayStep {
            at: "2026-12-29T10:00:00Z".to_string(),
            why: WhyItMoved::Read,
            moved: vec![LevelChange {
                area: Area::Concept {
                    name: "Retries".to_string(),
                },
                before,
                after,
            }],
        }
    }

    #[test]
    fn it_starts_a_week_ago_and_ends_now() {
        let mut replay = Replay::of(vec![step(1, 3), step(3, 4)]);
        let retries = NodeId::Concept("Retries".to_string());
        assert_eq!(replay.level(&retries), Some(1));
        assert!(replay.next());
        assert_eq!(replay.level(&retries), Some(3));
        assert!(replay.next());
        assert_eq!(replay.level(&retries), Some(4));
        assert!(!replay.next());
    }

    #[test]
    fn a_long_week_plays_faster() {
        assert_eq!(Replay::of(vec![step(1, 2)]).pause(), ONE_STEP);
        assert_eq!(Replay::of(vec![step(1, 2); 500]).pause(), SHORTEST_STEP);
    }

    #[test]
    fn the_last_day_is_today() {
        let today = "2026-12-31".parse().unwrap();
        let days = last_days(today);
        assert_eq!(days[0], "2026-12-25".parse().unwrap());
        assert_eq!(days[6], today);
    }
}
