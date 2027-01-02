use gpui::prelude::FluentBuilder;
use gpui::{
    Anchor, App, Context, Div, InteractiveElement, IntoElement, ParentElement, Render, Stateful,
    StatefulInteractiveElement, Styled, Window, div, px,
};
use tako_terminal::visible;

use super::events::{EVENTS, SHOWN_FIRST};
use super::{StartsWith, TriggerForm, Watches, said};
use crate::bots_page::settings::draw::yellow_box;
use crate::parts::button::{NamedButton, is_a_stop_for_tab};
use crate::parts::check_box::{CheckBoxState, check_box};
use crate::parts::dropdown::dropdown;
use crate::parts::field::{FIELD_HEIGHT, one_line};
use crate::parts::menu::under_a_control_in_a_dialog;
use crate::parts::segments::{segment, segments};
use crate::pull_requests::draw::{blue_text, note};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const YOUR_CHAT: &str = "It starts when you write to it, and ends when its goal is met.";
const YOUR_PRS: &str = "New commits, a failed check, a review, a comment, or a merge.";
const A_COMMAND: &str =
    "tako runs it in the sandbox. When it prints something new, the bot starts.";
const NEEDS_A_TUNNEL: &str =
    "GitHub needs a way to reach your Mac, like Tailscale Funnel. tako shows how, next.";
const STRANGERS_ON_GITHUB: &str = "Strangers can write on GitHub. Pick Ask or Accept edits first.";
const A_COMMAND_CAN_SAY_ANYTHING: &str =
    "A command can print text from strangers. Pick Ask or Accept edits first.";
const EVERY: &str = "every";
const MORE: &str = "More…";

impl Render for TriggerForm {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.palette().muted;
        let each = StartsWith::ALL.map(|starts_with| {
            segment(
                starts_with.id(),
                starts_with.label(),
                self.starts_with == starts_with,
                cx,
            )
            .on_click(cx.listener(move |form, _, _, cx| form.start_with(starts_with, cx)))
        });
        let column = div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(div().flex().child(segments(each, cx)));
        let (column, says) = match self.starts_with {
            StartsWith::YourChat => (column, Some(note(YOUR_CHAT, muted, cx))),
            StartsWith::SetTimes => (column.child(self.times.clone()), None),
            StartsWith::AChange => {
                let says = match self.watches {
                    Watches::YourPullRequests => YOUR_PRS,
                    Watches::ACommand => A_COMMAND,
                };
                let column = column.child(self.what_it_watches(window, cx));
                (column, Some(note(says, muted, cx)))
            }
            StartsWith::GitHub => {
                let says = note(NEEDS_A_TUNNEL, cx.palette().soon, cx);
                (column.child(self.event_boxes(cx)), Some(says))
            }
        };
        if self.is_ruled_out_by_its_mode() {
            return column.child(self.pick_a_mode_first(cx));
        }
        column.children(says)
    }
}

impl TriggerForm {
    fn pick_a_mode_first(&self, cx: &App) -> Div {
        let why = match (self.starts_with, self.watches) {
            (StartsWith::AChange, Watches::ACommand) => A_COMMAND_CAN_SAY_ANYTHING,
            _ => STRANGERS_ON_GITHUB,
        };
        let title = format!("This bot is in {}", self.mode.name());
        yellow_box(title, why, cx).debug_selector(|| "pick-a-mode-first".to_string())
    }

    fn what_it_watches(&self, window: &Window, cx: &Context<Self>) -> Div {
        let each = [
            (Watches::YourPullRequests, "watches-your-prs", "Your PRs"),
            (Watches::ACommand, "watches-a-command", "A command"),
        ];
        let each = each.map(|(watches, id, label)| {
            segment(id, label, self.watches == watches, cx)
                .on_click(cx.listener(move |form, _, _, cx| form.watch(watches, cx)))
        });
        let row = div()
            .flex()
            .items_center()
            .gap(px(8.))
            .child(segments(each, cx));
        if self.watches == Watches::YourPullRequests {
            return row;
        }
        let command = one_line(
            "command-of-a-bot",
            &self.command,
            TextRole::Mono,
            window,
            cx,
        );
        row.child(command.flex_1())
            .child(note(EVERY, cx.palette().muted, cx).flex_none())
            .child(self.every_dropdown(cx))
    }

    fn every_dropdown(&self, cx: &Context<Self>) -> Div {
        let button = dropdown("how-often", visible(&said(&self.command_every)), cx)
            .debug_selector(|| "how-often".to_string())
            .h(px(FIELD_HEIGHT));
        let button = match &self.every_menu {
            Some(_) => button,
            None => button.on_click(cx.listener(|form, _, window, cx| form.open_every(window, cx))),
        };
        let menu = self.every_menu.as_ref().map(|open| open.menu.clone());
        div()
            .relative()
            .flex_none()
            .child(button)
            .children(menu.map(|menu| under_a_control_in_a_dialog(menu, Anchor::TopRight)))
    }

    fn event_boxes(&self, cx: &Context<Self>) -> Div {
        let shown = if self.shows_more_events {
            EVENTS.len()
        } else {
            SHOWN_FIRST
        };
        let known = EVENTS[..shown]
            .iter()
            .map(|event| (event.name, event.short));
        let boxes = known
            .map(|(name, short)| self.event_box(name.to_string(), short.to_string(), cx))
            .collect::<Vec<_>>();
        let others = self.events.iter();
        let others = others.filter(|name| EVENTS.iter().all(|event| event.name != **name));
        let others = others
            .map(|name| self.event_box(name.clone(), visible(name), cx))
            .collect::<Vec<_>>();
        let more = blue_text("more-events", MORE, cx)
            .on_click(cx.listener(|form, _, _, cx| form.show_more_events(cx)));
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(8.))
            .children(boxes)
            .children(others)
            .children((!self.shows_more_events).then_some(more))
    }

    fn event_box(&self, name: String, label: String, cx: &Context<Self>) -> Stateful<Div> {
        let palette = cx.palette();
        let is_on = self.events.contains(&name);
        let state = if is_on {
            CheckBoxState::On
        } else {
            CheckBoxState::Off
        };
        let id = format!("event-{name}");
        let selector = id.clone();
        let border = if is_on {
            palette.active
        } else {
            palette.border_strong
        };
        is_a_stop_for_tab(div().id(id.clone()).button_named(label.clone()))
            .debug_selector(move || selector)
            .flex()
            .flex_none()
            .items_center()
            .gap(px(6.))
            .h(px(26.))
            .px(px(8.))
            .rounded(px(6.))
            .border_1()
            .border_color(hsla(border))
            .when(is_on, |chip| chip.bg(hsla(palette.ice)))
            .text_role(TextRole::Detail, cx)
            .text_color(hsla(palette.text))
            .cursor_pointer()
            .child(check_box(format!("box-of-{id}"), state, cx))
            .child(label)
            .on_click(cx.listener(move |form, _, _, cx| form.turn_event(&name, cx)))
    }
}
