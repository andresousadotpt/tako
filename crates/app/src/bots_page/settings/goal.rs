use gpui::{
    App, AppContext, Context, Div, Entity, InteractiveElement, KeyDownEvent, ParentElement,
    StatefulInteractiveElement, Styled, Subscription, Window, div, px,
};
use gpui_component::input::{InputEvent, TextareaState};
use tako_protocol::bot::setup::BotChange;
use tako_protocol::bot::{Bot, BotFields};

use super::draw::{SIDE, name};
use super::rows::row;
use super::{Setting, fields_of, labels};
use crate::bots_page::{BotsPage, labels as page_labels};
use crate::parts::field::several_lines;
use crate::pull_requests::draw::{buttons, gray_button, main_button, note, other_button};
use crate::theme::TakoTheme;

const FEWEST_LINES: usize = 3;
const MOST_LINES: usize = 14;

pub(super) struct GoalEditor {
    text: Entity<TextareaState>,
    pub hash: String,
    _changes: Subscription,
}

impl GoalEditor {
    fn goal(&self, cx: &App) -> String {
        self.text.read(cx).value().trim().to_string()
    }
}

impl BotsPage {
    pub(in crate::bots_page) fn edit_the_goal(
        &mut self,
        window: &mut Window,
        cx: &mut Context<BotsPage>,
    ) {
        let Some(fields) = self.selected_bot().and_then(fields_of) else {
            return;
        };
        let (goal, hash) = (fields.goal.clone(), fields.hash.clone());
        let text = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(FEWEST_LINES, MOST_LINES)
                .default_value(goal)
        });
        let changes = cx.subscribe(&text, |_, _, event, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        });
        text.update(cx, |text, cx| text.focus(window, cx));
        self.settings.trouble = None;
        self.settings.goal = Some(GoalEditor {
            text,
            hash,
            _changes: changes,
        });
        cx.notify();
    }

    fn keep_the_old_goal(&mut self, cx: &mut Context<BotsPage>) {
        self.settings.goal = None;
        self.settings.trouble = None;
        cx.notify();
    }

    fn save_the_goal(&mut self, cx: &mut Context<BotsPage>) {
        let Some(editor) = &self.settings.goal else {
            return;
        };
        let (goal, hash) = (editor.goal(cx), editor.hash.clone());
        self.change_what_it_read(Setting::Goal, hash, BotChange::Goal(goal), cx);
    }

    pub(super) fn goal_setting(
        &self,
        bot: &Bot,
        fields: &BotFields,
        window: &Window,
        cx: &Context<BotsPage>,
    ) -> Div {
        let muted = cx.palette().muted;
        let Some(editor) = &self.settings.goal else {
            let edit = other_button("edit-the-goal", labels::EDIT, cx)
                .on_click(cx.listener(|page, _, window, cx| page.edit_the_goal(window, cx)));
            let goal = note(page_labels::first_line(&fields.goal), muted, cx).truncate();
            return row(page_labels::GOAL, goal, Some(div().child(edit)), cx);
        };
        let cancel = other_button("keep-the-old-goal", page_labels::CANCEL, cx)
            .on_click(cx.listener(|page, _, _, cx| page.keep_the_old_goal(cx)));
        let can_save = !editor.goal(cx).is_empty() && !self.settings.is_saving;
        let save = if can_save {
            main_button("save-the-goal", labels::SAVE, cx)
                .on_click(cx.listener(|page, _, _, cx| page.save_the_goal(cx)))
        } else {
            gray_button("save-the-goal", labels::SAVE, cx)
        };
        div()
            .flex()
            .flex_col()
            .gap(px(8.))
            .px(px(SIDE))
            .py(px(10.))
            .on_key_down(cx.listener(|page, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" {
                    cx.stop_propagation();
                    page.keep_the_old_goal(cx);
                }
            }))
            .child(name(page_labels::GOAL, cx))
            .child(several_lines("text-of-the-goal", &editor.text, window, cx))
            .children(self.why_it_isnt_saved(&bot.id, Setting::Goal, cx))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.))
                    .child(note(labels::ITS_NEXT_RUN, muted, cx))
                    .child(buttons().flex_none().child(cancel).child(save)),
            )
    }
}
