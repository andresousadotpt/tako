use gpui::prelude::FluentBuilder;
use gpui::{
    Anchor, AnyElement, App, Context, Div, Entity, InteractiveElement, IntoElement, KeyDownEvent,
    ParentElement, Pixels, Render, Role, SharedString, Stateful, StatefulInteractiveElement,
    Styled, Window, anchored, canvas, deferred, div, point, px,
};
use gpui_component::tooltip::Tooltip;
use gpui_component::{ActiveTheme, Icon};
use gpui_kit_assets::IconName;
use tako_protocol::agent::shown_name;
use tako_protocol::session::SessionArm;

use super::standing::{AgentsCli, Standing, WhyNot, cli_of};
use super::{OpenBox, Refusal, TerminalBox, labels};
use crate::parts::button::{ButtonKind, NamedButton, button};
use crate::parts::error_line::ASK_AN_AGENT;
use crate::parts::hover_text::hover_text;
use crate::parts::raised::raised;
use crate::parts::repo_badge::{BadgeSize, badge_unless_scratch};
use crate::session_header::fit::TerminalForm;
use crate::theme::palette::Color;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const WIDTH: Pixels = px(380.);
const CORNERS: f32 = 10.;
const GAP: Pixels = px(8.);
const LINE_HEIGHT: Pixels = px(18.);
const ROW_HEIGHT: f32 = 30.;
const ROW_GAP: f32 = 2.;
const ROWS_BEFORE_SCROLLING: f32 = 8.;
const CHECK_WIDTH: Pixels = px(11.);
const CHECK: &str = "✓";
const COMMAND_HEIGHT: Pixels = px(32.);
const UNDER_THE_BUTTON: Pixels = px(15.5);
const WINDOW_MARGIN: Pixels = px(8.);
const PRIORITY: usize = 200;
pub const SHORTCUT: &str = "⌘T";
pub const BETWEEN_THE_LABEL_AND_THE_KEYS: f32 = 7.;

pub fn row_id(arm: &SessionArm) -> String {
    format!("open-in-terminal-{}", arm.arm)
}

pub fn header_button(
    terminal_box: &Entity<TerminalBox>,
    form: TerminalForm,
    has_an_arm: bool,
    on_press: impl Fn(&mut Window, &mut App) + 'static,
    cx: &App,
) -> impl IntoElement {
    let palette = cx.palette();
    let is_open = terminal_box.read(cx).is_open();
    let place = terminal_box.read(cx).button_place.clone();
    let (label, keys) = if has_an_arm {
        (palette.text_soft, palette.muted)
    } else {
        (palette.faint, palette.faint)
    };
    let hover = hsla(palette.fill);
    let shown = div()
        .id("open-in-terminal")
        .debug_selector(|| "open-in-terminal".to_string())
        .flex()
        .flex_none()
        .items_center()
        .gap(px(BETWEEN_THE_LABEL_AND_THE_KEYS))
        .h(px(29.))
        .rounded(px(6.))
        .border_1()
        .border_color(hsla(palette.border))
        .text_role(TextRole::Detail, cx)
        .text_color(hsla(label))
        .whitespace_nowrap()
        .when(is_open, |button| button.bg(hover))
        .when(form == TerminalForm::Icon, |button| {
            button
                .w(px(29.))
                .justify_center()
                .child(Icon::new(IconName::SquareTerminal).size(px(15.)))
        })
        .when(form != TerminalForm::Icon, |button| {
            button.px(px(10.)).child(labels::OPEN_IN_TERMINAL)
        })
        .when(form == TerminalForm::WithKeys, |button| {
            button.child(
                div()
                    .text_role(TextRole::Small, cx)
                    .text_color(hsla(keys))
                    .child(SHORTCUT),
            )
        });
    let shown = if has_an_arm {
        shown
            .cursor_pointer()
            .hover(move |style| style.bg(hover))
            .on_click(move |_, window, cx| on_press(window, cx))
            .when(form == TerminalForm::Icon && !is_open, |button| {
                button.tooltip(hover_text(format!(
                    "{}  {SHORTCUT}",
                    labels::OPEN_IN_TERMINAL
                )))
            })
    } else {
        shown.tooltip(|window, cx| Tooltip::new(labels::START_AN_ARM_FIRST).build(window, cx))
    };
    let remember_place = canvas(move |bounds, _, _| place.set(bounds), |_, _, _, _| {})
        .absolute()
        .top_0()
        .left_0()
        .size_full();
    div()
        .relative()
        .child(shown)
        .child(remember_place)
        .child(terminal_box.clone())
}

impl TerminalBox {
    fn card(&self, open: &OpenBox, cx: &Context<TerminalBox>) -> Option<Stateful<Div>> {
        let picked = self.picked(cx)?;
        let arms = self.arms(cx);
        let standing = self.standing(picked, cx);
        let only_arm_has_no_cli = arms.len() == 1 && standing == Standing::CantOpen(WhyNot::NoCli);
        let card = raised(CORNERS, cx)
            .id("terminal-box")
            .debug_selector(|| "terminal-box".to_string())
            .track_focus(&open.focus)
            .on_key_down(cx.listener(TerminalBox::on_key))
            .occlude()
            .flex_col()
            .items_start()
            .gap(GAP)
            .w(WIDTH)
            .p(px(14.))
            .child(
                div()
                    .text_role(TextRole::Label, cx)
                    .text_color(hsla(cx.palette().text))
                    .child(labels::TITLE),
            )
            .when(!only_arm_has_no_cli, |card| {
                card.child(paragraph(labels::INTRO, cx.palette().muted, cx))
                    .child(self.rows(picked, cx))
            })
            .children(self.about(picked, &standing, cx));
        Some(card)
    }

    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<TerminalBox>) {
        match event.keystroke.key.as_str() {
            "escape" => self.close(window, cx),
            "up" => self.pick_the_next(-1, cx),
            "down" => self.pick_the_next(1, cx),
            "enter" => self.press_the_first_button(window, cx),
            _ => {}
        }
    }

    fn rows(&self, picked: &SessionArm, cx: &Context<TerminalBox>) -> impl IntoElement {
        let rows = self
            .arms(cx)
            .iter()
            .map(|arm| self.row(arm, arm.arm == picked.arm, cx));
        div()
            .id("arms-to-open")
            .role(Role::ListBox)
            .flex()
            .flex_col()
            .flex_none()
            .w_full()
            .gap(px(ROW_GAP))
            .max_h(px((ROW_HEIGHT + ROW_GAP) * ROWS_BEFORE_SCROLLING))
            .overflow_y_scroll()
            .children(rows)
    }

    fn row(&self, arm: &SessionArm, is_picked: bool, cx: &Context<TerminalBox>) -> Stateful<Div> {
        let palette = cx.palette();
        let standing = self.standing(arm, cx);
        let can_open = !matches!(standing, Standing::CantOpen(_));
        let detail = standing.detail(arm, self.connection.read(cx).agents());
        let (role, name, about) = if is_picked {
            (TextRole::Label, palette.text, palette.label)
        } else if can_open {
            (TextRole::Body, palette.text, palette.muted)
        } else {
            (TextRole::Body, palette.faint, palette.muted)
        };
        let selector = row_id(arm);
        let picking = arm.arm.clone();
        div()
            .id(SharedString::from(row_id(arm)))
            .debug_selector(move || selector)
            .role(Role::ListBoxOption)
            .aria_selected(is_picked)
            .aria_label(format!("{}, {detail}", arm.arm))
            .flex()
            .flex_none()
            .items_center()
            .gap(GAP)
            .h(px(ROW_HEIGHT))
            .px(GAP)
            .rounded(px(6.))
            .cursor_pointer()
            .when(is_picked, |row| row.bg(hsla(palette.fill)))
            .on_click(cx.listener(move |this, _, _, cx| this.pick(picking.clone(), cx)))
            .child(
                div()
                    .flex_none()
                    .w(CHECK_WIDTH)
                    .text_role(TextRole::Button, cx)
                    .text_color(hsla(palette.tako_blue_text))
                    .when(is_picked, |mark| mark.child(CHECK)),
            )
            .children(badge_unless_scratch(&arm.repo.0, BadgeSize::Large, cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_role(role, cx)
                    .text_color(hsla(name))
                    .child(arm.arm.to_string()),
            )
            .child(
                div()
                    .flex_none()
                    .text_role(TextRole::Small, cx)
                    .text_color(hsla(about))
                    .child(detail),
            )
    }

    fn about(
        &self,
        arm: &SessionArm,
        standing: &Standing,
        cx: &Context<TerminalBox>,
    ) -> Vec<AnyElement> {
        match standing {
            Standing::CanOpen => self.how_to_open(arm, cx),
            Standing::InTheTerminalTab(_) => {
                vec![first_button(labels::SHOW_THE_TERMINAL, cx).into_any_element()]
            }
            Standing::CantOpen(why) => {
                let reason = why.reason(arm, self.connection.read(cx).agents());
                let button = match why {
                    WhyNot::NotTrusted(_) => first_button(labels::REVIEW, cx),
                    _ => button_that_is_off(labels::OPEN_IN_TERMINAL, cx),
                };
                vec![
                    paragraph(reason, cx.palette().text_soft, cx)
                        .debug_selector(|| "why-it-cant-open".to_string())
                        .into_any_element(),
                    button.into_any_element(),
                ]
            }
        }
    }

    fn how_to_open(&self, arm: &SessionArm, cx: &Context<TerminalBox>) -> Vec<AnyElement> {
        let palette = cx.palette();
        let agents = self.connection.read(cx).agents();
        let refusal = self.refusal(&arm.arm, cx);
        let note = match cli_of(arm, agents) {
            AgentsCli::Known(cli) => cli.note.clone(),
            AgentsCli::Unknown | AgentsCli::None => None,
        };
        let rules = labels::own_rules(shown_name(agents, &arm.agent));
        let parts = [
            refusal
                .as_ref()
                .map(|refusal| self.refusal_line(refusal, cx)),
            Some(self.command(arm, cx).into_any_element()),
            Some(paragraph(rules, palette.text_soft, cx).into_any_element()),
            note.map(|note| paragraph(note, palette.muted, cx).into_any_element()),
            Some(self.buttons(arm, refusal, cx)),
        ];
        parts.into_iter().flatten().collect()
    }

    fn refusal_line(&self, refusal: &Refusal, cx: &Context<TerminalBox>) -> AnyElement {
        let palette = cx.palette();
        let (text, color) = match refusal {
            Refusal::ProtectionIsOff => (labels::PROTECTION_IS_OFF.to_string(), palette.text_soft),
            Refusal::TooManyTerminals(limit) => {
                (labels::too_many_terminals(*limit), palette.text_soft)
            }
            Refusal::Failed { message, .. } => (message.clone(), palette.error),
        };
        div()
            .debug_selector(|| "why-it-didnt-open".to_string())
            .flex()
            .flex_col()
            .w_full()
            .child(paragraph(text, color, cx))
            .children(self.ask_error.clone().map(|error| {
                paragraph(error, palette.error, cx)
                    .debug_selector(|| "terminal-box-ask-error".to_string())
            }))
            .into_any_element()
    }

    fn command(&self, arm: &SessionArm, cx: &Context<TerminalBox>) -> impl IntoElement {
        let palette = cx.palette();
        let is_dark = cx.theme().is_dark();
        let (copy, copy_selector) = if self.has_copied(&arm.arm) {
            (labels::COPIED, "copied-attach-command")
        } else {
            (labels::COPY, "copy-attach-command")
        };
        let command = self
            .session
            .as_ref()
            .map(|session| labels::attach_command(session, &arm.arm))
            .unwrap_or_default();
        div()
            .debug_selector(|| "attach-command".to_string())
            .flex()
            .flex_none()
            .items_center()
            .gap(GAP)
            .w_full()
            .h(COMMAND_HEIGHT)
            .px(px(10.))
            .rounded(px(6.))
            .bg(hsla(if is_dark {
                palette.background
            } else {
                palette.log_box
            }))
            .when(is_dark, |command| {
                command.border_1().border_color(hsla(palette.border))
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_role(TextRole::Mono, cx)
                    .text_color(hsla(palette.log_text))
                    .child(format!("$ {command}")),
            )
            .child(
                div()
                    .id("copy-attach-command")
                    .button_named(copy)
                    .debug_selector(move || copy_selector.to_string())
                    .flex_none()
                    .cursor_pointer()
                    .text_role(TextRole::Small, cx)
                    .text_color(hsla(palette.log_muted))
                    .child(copy)
                    .on_click(cx.listener(|this, _, _, cx| this.copy(cx))),
            )
    }

    fn buttons(
        &self,
        arm: &SessionArm,
        refusal: Option<Refusal>,
        cx: &Context<TerminalBox>,
    ) -> AnyElement {
        if self.opening.as_ref() == Some(&arm.arm) {
            return button_that_is_off(labels::OPENING, cx).into_any_element();
        }
        if !self.can_open_a_terminal(&arm.arm, cx) {
            return button_that_is_off(labels::OPEN_IN_TERMINAL, cx).into_any_element();
        }
        let Some(Refusal::Failed { message, at }) = refusal else {
            return first_button(labels::OPEN_IN_TERMINAL, cx).into_any_element();
        };
        let ask = small_button("terminal-box-ask", ASK_AN_AGENT, ButtonKind::Secondary, cx)
            .on_click(
                cx.listener(move |this, _, _, cx| this.ask_an_agent(message.clone(), at, cx)),
            );
        div()
            .flex()
            .gap(px(6.))
            .child(first_button(crate::labels::TRY_AGAIN, cx))
            .child(ask)
            .into_any_element()
    }

    fn overlay(&self, window: &Window, cx: &Context<TerminalBox>) -> Option<Vec<AnyElement>> {
        let card = self.card(self.open.as_ref()?, cx)?;
        let area = window.viewport_size();
        let behind = div()
            .id("terminal-box-behind")
            .w(area.width)
            .h(area.height)
            .occlude()
            .on_any_mouse_down(cx.listener(|this, _, window, cx| this.close(window, cx)));
        Some(vec![
            deferred(anchored().position(point(px(0.), px(0.))).child(behind))
                .with_priority(PRIORITY)
                .into_any_element(),
            deferred(
                anchored()
                    .attach(self.button_place.get(), Anchor::BottomRight)
                    .anchor(Anchor::TopRight)
                    .offset(point(px(0.), UNDER_THE_BUTTON))
                    .snap_to_window_with_margin(WINDOW_MARGIN)
                    .child(card),
            )
            .with_priority(PRIORITY + 1)
            .into_any_element(),
        ])
    }
}

impl Render for TerminalBox {
    fn render(&mut self, window: &mut Window, cx: &mut Context<TerminalBox>) -> impl IntoElement {
        div()
            .absolute()
            .children(self.overlay(window, cx).into_iter().flatten())
    }
}

fn paragraph(text: impl Into<SharedString>, color: Color, cx: &App) -> Div {
    div()
        .w_full()
        .text_role(TextRole::Detail, cx)
        .line_height(LINE_HEIGHT)
        .text_color(hsla(color))
        .child(text.into())
}

fn first_button(label: &'static str, cx: &Context<TerminalBox>) -> Stateful<Div> {
    small_button("terminal-box-button", label, ButtonKind::Primary, cx)
        .on_click(cx.listener(|this, _, window, cx| this.press_the_first_button(window, cx)))
}

fn button_that_is_off(label: &'static str, cx: &App) -> Stateful<Div> {
    small_button("terminal-box-button-off", label, ButtonKind::Disabled, cx)
        .text_role(TextRole::Button, cx)
}

fn small_button(
    id: &'static str,
    label: &'static str,
    kind: ButtonKind,
    cx: &App,
) -> Stateful<Div> {
    button(id, label, kind, cx)
        .debug_selector(move || id.to_string())
        .px(px(10.))
        .py(px(5.))
}
