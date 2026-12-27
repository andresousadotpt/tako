use gpui::{
    AnyElement, App, AppContext, Context, Entity, Focusable, InteractiveElement, IntoElement,
    ParentElement, Styled, Window, div, px,
};
use gpui_component::Size;
use gpui_component::input::{InputEvent, Textarea, TextareaState};
use tako_protocol::task::{LoopRun, LoopRunState, TaskId, YourWords};
use tako_protocol::types::SessionId;

use super::LoopRunCard;
use crate::labels;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const FEWEST_LINES: usize = 1;
const MOST_LINES: usize = 8;
const LINE: f32 = 19.;
const WIDEST: f32 = 420.;

pub(super) type Gate = (SessionId, TaskId);

impl LoopRunCard {
    pub(super) fn make_the_field(&mut self, window: &mut Window, cx: &mut Context<LoopRunCard>) {
        let Some((gate, write_to)) = self.gate_you_write_at(cx) else {
            return;
        };
        if self.fields.contains_key(&gate) {
            return;
        }
        let field = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(FEWEST_LINES, MOST_LINES)
                .placeholder(labels::loop_run::write_to(&write_to))
        });
        cx.subscribe(&field, |card, _, event: &InputEvent, cx| match event {
            InputEvent::PressEnter {
                secondary: true, ..
            } => card.go_on(cx),
            _ => cx.notify(),
        })
        .detach();
        self.fields.insert(gate, field);
    }

    pub(super) fn your_words(&self, cx: &App) -> Option<String> {
        let text = self.field(cx)?.read(cx).value().trim().to_string();
        (!text.is_empty()).then_some(text)
    }

    #[cfg(test)]
    pub fn write(&mut self, words: &str, window: &mut Window, cx: &mut Context<LoopRunCard>) {
        self.make_the_field(window, cx);
        if let Some(field) = self.field(cx).cloned() {
            field.update(cx, |field, cx| {
                field.set_value(words.to_string(), window, cx);
                field.focus(window, cx);
            });
        }
    }

    fn field(&self, cx: &App) -> Option<&Entity<TextareaState>> {
        let (gate, _) = self.gate_you_write_at(cx)?;
        self.fields.get(&gate)
    }

    fn gate_you_write_at(&self, cx: &App) -> Option<(Gate, Vec<String>)> {
        let task = self.task(cx)?;
        match &task.run.as_ref()?.state {
            LoopRunState::WaitsForYou { write_to, .. } if !write_to.is_empty() => {
                let gate = (task.session.clone(), task.task.clone());
                Some((gate, write_to.clone()))
            }
            _ => None,
        }
    }

    pub(super) fn field_of_the_gate(
        &self,
        window: &Window,
        cx: &Context<LoopRunCard>,
    ) -> Option<AnyElement> {
        let field = self.field(cx)?;
        let palette = cx.palette();
        let has_focus = field.read(cx).focus_handle(cx).is_focused(window);
        let border = if has_focus {
            palette.active
        } else {
            palette.border_strong
        };
        let shown = div()
            .debug_selector(|| "loop-your-words".to_string())
            .w_full()
            .px(px(10.))
            .py(px(9.))
            .rounded(px(6.))
            .border_1()
            .border_color(hsla(border))
            .bg(hsla(palette.background))
            .child(
                div()
                    .mx(-Size::Medium.input_px())
                    .my(-Size::Medium.input_py())
                    .text_role(TextRole::Body, cx)
                    .line_height(px(LINE))
                    .text_color(hsla(palette.text))
                    .child(
                        Textarea::new(field)
                            .appearance(false)
                            .readonly(self.is_going_on),
                    ),
            );
        Some(shown.into_any_element())
    }
}

pub(super) fn what_you_wrote(run: &LoopRun, cx: &App) -> Vec<AnyElement> {
    run.your_words
        .iter()
        .map(|words| bubble(words, cx))
        .collect()
}

fn bubble(words: &YourWords, cx: &App) -> AnyElement {
    let palette = cx.palette();
    let to = div()
        .text_role(TextRole::Detail, cx)
        .text_color(hsla(palette.muted))
        .child(labels::loop_run::to(&words.to));
    let text = div()
        .text_role(TextRole::Body, cx)
        .text_color(hsla(palette.text))
        .child(words.text.clone());
    div()
        .debug_selector(|| "loop-what-you-wrote".to_string())
        .flex()
        .justify_end()
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(3.))
                .min_w_0()
                .max_w(px(WIDEST))
                .px(px(14.))
                .py(px(8.))
                .rounded(px(12.))
                .bg(hsla(palette.fill))
                .child(to)
                .child(text),
        )
        .into_any_element()
}
