use std::ops::Range;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, Context, Div, Entity, EventEmitter, InteractiveElement, IntoElement,
    ParentElement, Render, ScrollStrategy, SharedString, Stateful, StatefulInteractiveElement,
    Styled, Subscription, UniformListScrollHandle, Window, div, px, uniform_list,
};
use jiff::tz::TimeZone;
use tako_protocol::agent::Agent;
use tako_protocol::arm::ArmId;
use tako_protocol::types::SessionId;

use super::lines::{self, Line, Reading, Tone};
use crate::connection::Connection;
use crate::labels::activity as texts;
use crate::parts::button::NamedButton;
use crate::parts::dropdown::CHEVRON;
use crate::parts::repo_badge::{BadgeSize, badge_unless_scratch};
use crate::parts::scroll_bar::scroll_bar;
use crate::theme::palette::Color;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const ROWS_IN_VIEW: usize = 5;
const ROW_HEIGHT: f32 = 22.;
const EDGE: f32 = 17.;
const TIME_WIDTH: f32 = 46.;
const CHARACTER_WIDTH: f32 = 6.8;
const FEWEST_NAME_CHARACTERS: usize = 9;
const MOST_NAME_CHARACTERS: usize = 18;
const SCROLL_BAR_WIDTH: f32 = 4.;
const HALF_A_ROW: f32 = ROW_HEIGHT / 2.;
const FOLD_UP: &str = "⌃";

pub struct ShowTurn {
    pub arm: ArmId,
    pub turns_after: Option<usize>,
}

pub struct ActivityList {
    connection: Entity<Connection>,
    session: Option<SessionId>,
    agents: Vec<Agent>,
    you_folded: Option<bool>,
    starts_folded: bool,
    lines: Vec<Line>,
    actions: u32,
    scroll: UniformListScrollHandle,
    _subscription: Subscription,
}

impl EventEmitter<ShowTurn> for ActivityList {}

impl ActivityList {
    pub fn new(connection: Entity<Connection>, cx: &mut Context<ActivityList>) -> ActivityList {
        ActivityList {
            _subscription: cx.observe(&connection, |list, _, cx| list.read_the_lines(cx)),
            connection,
            session: None,
            agents: Vec::new(),
            you_folded: None,
            starts_folded: false,
            lines: Vec::new(),
            actions: 0,
            scroll: UniformListScrollHandle::new(),
        }
    }

    pub fn show(&mut self, session: Option<SessionId>, cx: &mut Context<ActivityList>) {
        self.session = session;
        self.lines.clear();
        self.scroll = UniformListScrollHandle::new();
        self.read_the_lines(cx);
    }

    pub fn set_agents(&mut self, agents: Vec<Agent>, cx: &mut Context<ActivityList>) {
        self.agents = agents;
        self.read_the_lines(cx);
    }

    pub fn start_folded(&mut self, starts_folded: bool, cx: &mut Context<ActivityList>) {
        if self.starts_folded != starts_folded {
            self.starts_folded = starts_folded;
            cx.notify();
        }
    }

    pub fn open(&mut self, cx: &mut Context<ActivityList>) {
        self.fold(false, cx);
    }

    fn fold(&mut self, is_folded: bool, cx: &mut Context<ActivityList>) {
        self.you_folded = Some(is_folded);
        self.go_to_the_end();
        cx.notify();
    }

    fn is_folded(&self) -> bool {
        self.you_folded.unwrap_or(self.starts_folded)
    }

    fn read_the_lines(&mut self, cx: &mut Context<ActivityList>) {
        let (lines, actions) = self.lines_now(cx).unwrap_or_default();
        if lines == self.lines && actions == self.actions {
            return;
        }
        let follows = self.lines.is_empty() || self.is_at_the_end();
        self.lines = lines;
        self.actions = actions;
        if follows {
            self.go_to_the_end();
        }
        cx.notify();
    }

    fn lines_now(&self, cx: &App) -> Option<(Vec<Line>, u32)> {
        let session = self.session.as_ref()?;
        let sessions = self.connection.read(cx).live_sessions();
        let live = sessions.session(session)?;
        let reading = Reading {
            live,
            prompts: sessions.prompts(session).collect(),
            agents: &self.agents,
            zone: &TimeZone::system(),
        };
        Some((lines::lines(&reading), lines::actions(live)))
    }

    fn is_at_the_end(&self) -> bool {
        let state = self.scroll.0.borrow();
        let below = state.base_handle.offset().y + state.base_handle.max_offset().y;
        below < px(HALF_A_ROW)
    }

    fn go_to_the_end(&self) {
        if let Some(last) = self.lines.len().checked_sub(1) {
            self.scroll.scroll_to_item(last, ScrollStrategy::Bottom);
        }
    }

    fn name_width(&self) -> f32 {
        let longest = self
            .lines
            .iter()
            .map(|line| line.name.chars().count())
            .max();
        let characters = longest
            .unwrap_or_default()
            .clamp(FEWEST_NAME_CHARACTERS, MOST_NAME_CHARACTERS);
        (characters + 1) as f32 * CHARACTER_WIDTH
    }

    fn title(&self, folded_line: Option<Div>, cx: &Context<ActivityList>) -> Stateful<Div> {
        let is_folded = self.is_folded();
        let palette = cx.palette();
        let mark = if is_folded { FOLD_UP } else { CHEVRON };
        div()
            .id("activity-title")
            .button_named(texts::ACTIVITY)
            .debug_selector(|| "activity-title".to_string())
            .flex()
            .flex_none()
            .items_center()
            .gap(px(24.))
            .h(px(30.))
            .px(px(EDGE))
            .cursor_pointer()
            .on_click(cx.listener(move |list, _, _, cx| list.fold(!is_folded, cx)))
            .child(
                div()
                    .flex_none()
                    .text_role(TextRole::Section, cx)
                    .text_color(hsla(palette.muted))
                    .child(texts::ACTIVITY),
            )
            .child(div().flex_1().min_w_0().children(folded_line))
            .child(
                div()
                    .debug_selector(|| "activity-count".to_string())
                    .flex_none()
                    .text_role(TextRole::Small, cx)
                    .text_color(hsla(palette.muted))
                    .child(format!("{}  {mark}", texts::actions(self.actions))),
            )
    }

    fn rows(&self, cx: &Context<ActivityList>) -> Div {
        let shown = self.lines.len().min(ROWS_IN_VIEW);
        let list = uniform_list(
            "activity-rows",
            self.lines.len(),
            cx.processor(|list, rows: Range<usize>, _, cx| {
                rows.map(|row| list.row(row, cx)).collect::<Vec<_>>()
            }),
        )
        .track_scroll(&self.scroll)
        .size_full();
        let scrolls = self.lines.len() > ROWS_IN_VIEW;
        div()
            .relative()
            .h(px(shown as f32 * ROW_HEIGHT))
            .child(list)
            .when(scrolls, |rows| {
                let bar = scroll_bar("activity-scroll", &self.scroll, px(SCROLL_BAR_WIDTH), cx);
                rows.child(bar)
            })
    }

    fn row(&self, place: usize, cx: &Context<ActivityList>) -> AnyElement {
        let Some(line) = self.lines.get(place) else {
            return div().into_any_element();
        };
        let palette = cx.palette();
        let hover = hsla(palette.fill);
        let (arm, turns_after) = (line.arm.clone(), line.turns_after);
        div()
            .id(SharedString::from(format!("activity-row-{place}")))
            .button_named(format!("{} {}", line.name, line.text))
            .debug_selector(move || format!("activity-row-{place}"))
            .flex()
            .items_center()
            .h(px(ROW_HEIGHT))
            .px(px(EDGE))
            .cursor_pointer()
            .hover(move |style| style.bg(hover))
            .on_click(cx.listener(move |_, _, _, cx| {
                let arm = arm.clone();
                cx.emit(ShowTurn { arm, turns_after });
            }))
            .text_role(TextRole::MonoSmall, cx)
            .text_color(hsla(color_of(line.tone, cx)))
            .child(
                div()
                    .flex_none()
                    .w(px(TIME_WIDTH))
                    .children(line.time.clone()),
            )
            .child(
                div()
                    .flex_none()
                    .w(px(self.name_width()))
                    .pr_2()
                    .truncate()
                    .child(line.name.clone()),
            )
            .child(what_it_did(line, cx))
            .into_any_element()
    }

    fn folded_line(&self, cx: &App) -> Option<Div> {
        let line = lines::one_to_show(&self.lines)?;
        Some(
            div()
                .debug_selector(|| "activity-folded-line".to_string())
                .flex()
                .items_center()
                .gap(px(10.))
                .text_role(TextRole::MonoSmall, cx)
                .text_color(hsla(color_of(line.tone, cx)))
                .child(div().flex_none().child(line.name.clone()))
                .child(div().min_w_0().truncate().child(line.text.clone())),
        )
    }
}

fn what_it_did(line: &Line, cx: &App) -> Div {
    let repo = line.repo.as_ref();
    let badge = repo.and_then(|repo| badge_unless_scratch(&repo.0, BadgeSize::Small, cx));
    div()
        .flex()
        .flex_1()
        .min_w_0()
        .items_center()
        .gap(px(6.))
        .children(badge)
        .child(div().min_w_0().truncate().child(line.text.clone()))
}

fn color_of(tone: Tone, cx: &App) -> Color {
    let palette = cx.palette();
    match tone {
        Tone::NeedsYou => palette.soon,
        Tone::Works => palette.text,
        Tone::Failed => palette.error,
        Tone::Ended => palette.muted,
        Tone::Waits => palette.faint,
    }
}

impl Render for ActivityList {
    fn render(&mut self, _: &mut Window, cx: &mut Context<ActivityList>) -> impl IntoElement {
        let list = div().flex().flex_none().flex_col();
        if self.lines.is_empty() {
            return list;
        }
        let is_folded = self.is_folded();
        let folded_line = is_folded.then(|| self.folded_line(cx)).flatten();
        let palette = cx.palette();
        list.debug_selector(|| "activity".to_string())
            .border_t_1()
            .border_color(hsla(palette.border))
            .bg(hsla(palette.subtle))
            .child(self.title(folded_line, cx))
            .when(!is_folded, |list| list.pb(px(12.)).child(self.rows(cx)))
    }
}
