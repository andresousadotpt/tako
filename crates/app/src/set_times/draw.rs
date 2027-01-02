use gpui::prelude::FluentBuilder;
use gpui::{
    Anchor, App, Context, Div, InteractiveElement, IntoElement, ParentElement, Render,
    StatefulInteractiveElement, Styled, Window, div, px,
};
use tako_protocol::schedule::CronRead;
use tako_terminal::visible;

use super::{DAYS, SetTimes, When};
use crate::parts::dropdown::dropdown;
use crate::parts::field::{FIELD_HEIGHT, one_line};
use crate::parts::menu::under_a_control_in_a_dialog;
use crate::parts::segments::{segment, segments};
use crate::pull_requests::draw::note;
use crate::schedules_page::labels::when_it_runs;
use crate::theme::TakoTheme;
use crate::theme::type_scale::TextRole;

const TIME_WIDTH: f32 = 66.;
const ON: &str = "on";
const AT: &str = "at";

impl Render for SetTimes {
    fn render(&mut self, window: &mut Window, cx: &mut Context<SetTimes>) -> impl IntoElement {
        let each = When::ALL.map(|when| {
            segment(when.id(), when.label(), self.when == when, cx)
                .on_click(cx.listener(move |times, _, _, cx| times.pick(when, cx)))
        });
        let word = |word: &'static str| note(word, cx.palette().muted, cx).flex_none();
        let time = || {
            one_line("time-of-day", &self.time, TextRole::Mono, window, cx)
                .flex_none()
                .w(px(TIME_WIDTH))
        };
        let row = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(segments(each, cx))
            .map(|row| match self.when {
                When::Hour => row,
                When::Day => row.child(word(AT)).child(time()),
                When::Week => row
                    .child(word(ON))
                    .child(self.day_dropdown(cx))
                    .child(word(AT))
                    .child(time()),
                When::Cron => row
                    .child(one_line("cron-line", &self.cron, TextRole::Mono, window, cx).flex_1()),
            });
        div()
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(row)
            .children(self.what_tako_reads(cx))
    }
}

impl SetTimes {
    fn what_tako_reads(&self, cx: &App) -> Option<Div> {
        let palette = cx.palette();
        let (id, text, color) = match self.read.as_ref()? {
            CronRead::Runs { when, next } => (
                "when-it-runs",
                when_it_runs(when, next, &(self.clock)()),
                palette.tako_blue_text,
            ),
            CronRead::Wrong { message } => ("wrong-cron-line", visible(message), palette.soon),
        };
        Some(note(text, color, cx).debug_selector(move || id.to_string()))
    }

    fn day_dropdown(&self, cx: &Context<SetTimes>) -> Div {
        let button = dropdown("day-of-the-week", DAYS[self.weekday], cx)
            .debug_selector(|| "day-of-the-week".to_string())
            .h(px(FIELD_HEIGHT));
        let button = match &self.days {
            Some(_) => button,
            None => {
                button.on_click(cx.listener(|times, _, window, cx| times.open_the_days(window, cx)))
            }
        };
        let menu = self.days.as_ref().map(|days| days.menu.clone());
        div()
            .relative()
            .flex_none()
            .child(button)
            .children(menu.map(|menu| under_a_control_in_a_dialog(menu, Anchor::TopLeft)))
    }
}
