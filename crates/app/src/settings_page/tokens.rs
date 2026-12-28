use gpui::{
    AnyElement, App, Context, Div, Entity, InteractiveElement, IntoElement, ParentElement, Render,
    SharedString, Styled, Subscription, Task, Window, div, px, relative,
};
use jiff::ZonedDateTime;
use tako_protocol::agent::shown_name;
use tako_protocol::usage::{TokensUsed, UsageLogSumResult};
use tako_terminal::visible;

use crate::connection::Connection;
use crate::labels::usage as labels;
use crate::link_state::LinkState;
use crate::settings_page::parts::{block_heading, card, detail_text, quiet_text};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const ROW_HEIGHT: f32 = 46.;
const NAME_WIDTH: f32 = 156.;
const COUNT_WIDTH: f32 = 100.;
const BAR_HEIGHT: f32 = 6.;
const SMALLEST_BAR: f32 = 4.;

pub struct TokensThisWeek {
    connection: Entity<Connection>,
    used: Option<UsageLogSumResult>,
    asked_in: Option<u64>,
    asking: Task<()>,
    _connection: Subscription,
}

impl TokensThisWeek {
    pub fn new(connection: Entity<Connection>, cx: &mut Context<TokensThisWeek>) -> TokensThisWeek {
        let watching = cx.observe(&connection, |tokens, connection, cx| {
            let generation = connection.read(cx).generation();
            if tokens.asked_in.is_some_and(|asked| asked != generation) {
                tokens.open(cx);
            }
        });
        TokensThisWeek {
            connection,
            used: None,
            asked_in: None,
            asking: Task::ready(()),
            _connection: watching,
        }
    }

    pub fn open(&mut self, cx: &mut Context<TokensThisWeek>) {
        let connection = self.connection.read(cx);
        self.asked_in = Some(connection.generation());
        if connection.state() != LinkState::Connected {
            return;
        }
        let Some(since) = last_monday(&ZonedDateTime::now()) else {
            return;
        };
        let asking = self
            .connection
            .update(cx, |connection, cx| connection.sum_usage_log(since, cx));
        self.asking = cx.spawn(async move |tokens, cx| {
            if let Ok(used) = asking.await {
                tokens
                    .update(cx, |tokens, cx| {
                        tokens.used = Some(used);
                        cx.notify();
                    })
                    .ok();
            }
        });
    }

    pub fn close(&mut self) {
        self.asked_in = None;
        self.asking = Task::ready(());
    }

    fn agents(&self, used: &[TokensUsed], cx: &App) -> Div {
        let agents = self.connection.read(cx).agents();
        let content = if used.is_empty() {
            card([nothing_yet(cx)], cx)
        } else {
            bars(used, |name| shown_name(agents, name).to_string(), cx)
        };
        block(labels::TOKENS_THIS_WEEK, content, cx)
            .child(quiet_text(labels::COUNTED_FROM_MONDAY, cx).mt(px(2.)))
    }
}

impl Render for TokensThisWeek {
    fn render(&mut self, _: &mut Window, cx: &mut Context<TokensThisWeek>) -> impl IntoElement {
        let blocks = self.used.as_ref().map(|used| {
            let bots = (!used.bots.is_empty()).then(|| {
                let bars = bars(&used.bots, visible, cx);
                block(labels::BOTS_THIS_WEEK, bars, cx)
            });
            std::iter::once(self.agents(&used.agents, cx)).chain(bots)
        });
        div()
            .debug_selector(|| "tokens-this-week".to_string())
            .flex()
            .flex_col()
            .gap(px(24.))
            .children(blocks.into_iter().flatten())
    }
}

fn last_monday(now: &ZonedDateTime) -> Option<String> {
    let monday = now.date().iso_week_date().first_of_week().ok()?.date();
    let midnight = monday.to_zoned_datetime(now.time_zone().clone()).ok()?;
    Some(midnight.timestamp().to_string())
}

fn block(heading: &'static str, content: Div, cx: &App) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(block_heading(heading, None, cx))
        .child(content)
}

fn nothing_yet(cx: &App) -> AnyElement {
    div()
        .debug_selector(|| "no-tokens-yet".to_string())
        .flex()
        .flex_col()
        .gap(px(3.))
        .px(px(14.))
        .py(px(12.))
        .child(
            div()
                .text_role(TextRole::Body, cx)
                .text_color(hsla(cx.palette().text))
                .child(labels::NO_TOKENS_YET),
        )
        .child(detail_text(labels::THE_FIRST_TURN_SHOWS_HERE, false, cx))
        .into_any_element()
}

fn bars(used: &[TokensUsed], shown: impl Fn(&str) -> String, cx: &App) -> Div {
    let most = used.iter().filter_map(|one| one.tokens).max();
    let rows = used.iter().map(|one| {
        let share = one.tokens.zip(most).map(|(tokens, most)| {
            let most = most.max(1);
            tokens as f32 / most as f32
        });
        bar_row(&one.name, shown(&one.name), one.tokens, share, cx)
    });
    card(rows.collect::<Vec<_>>(), cx)
}

fn bar_row(
    id: &str,
    name: String,
    tokens: Option<u64>,
    share: Option<f32>,
    cx: &App,
) -> AnyElement {
    let palette = cx.palette();
    let selector = format!("tokens-of-{id}");
    let (count, color) = match tokens {
        Some(tokens) => (labels::count(tokens), palette.text),
        None => (labels::NOT_REPORTED.to_string(), palette.muted),
    };
    let bar = share.map(|share| {
        div()
            .h_full()
            .w(relative(share))
            .min_w(px(SMALLEST_BAR))
            .rounded_full()
            .bg(hsla(palette.tako_blue))
    });
    div()
        .debug_selector(move || selector)
        .flex()
        .items_center()
        .h(px(ROW_HEIGHT))
        .px(px(14.))
        .child(
            div()
                .flex_none()
                .w(px(NAME_WIDTH))
                .pr_2()
                .truncate()
                .text_role(TextRole::Label, cx)
                .text_color(hsla(palette.text))
                .child(SharedString::from(name)),
        )
        .child(
            div()
                .flex_1()
                .h(px(BAR_HEIGHT))
                .rounded_full()
                .bg(hsla(palette.border))
                .children(bar),
        )
        .child(
            div()
                .flex()
                .flex_none()
                .justify_end()
                .w(px(COUNT_WIDTH))
                .text_role(TextRole::Detail, cx)
                .text_color(hsla(color))
                .child(count),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn monday_before(now: &str) -> Option<String> {
        last_monday(&now.parse().unwrap())
    }

    #[test]
    fn the_week_starts_on_monday_at_your_midnight() {
        let monday = Some("2026-12-21T00:00:00Z".to_string());
        assert_eq!(monday_before("2026-12-27T23:59:00[Europe/Lisbon]"), monday);
        assert_eq!(monday_before("2026-12-21T00:00:00[Europe/Lisbon]"), monday);
        assert_eq!(
            monday_before("2026-12-23T12:00:00[Asia/Tokyo]"),
            Some("2026-12-20T15:00:00Z".to_string())
        );
    }
}
