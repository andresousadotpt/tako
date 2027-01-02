use gpui::{
    AnyElement, App, AppContext, Context, Div, Entity, FocusHandle, InteractiveElement,
    KeyDownEvent, ParentElement, StatefulInteractiveElement, Styled, Subscription, Window, div,
};
use gpui_component::input::Enter;
use tako_protocol::CallError;
use tako_protocol::bot::setup::{BotChange, BotSaveParams, BotSaved, NewTrigger};
use tako_protocol::bot::{BotId, BotTrigger};

use super::{fields_of, labels};
use crate::bots_page::connect::Secret;
use crate::bots_page::new::{WIDTH, answers};
use crate::bots_page::trigger::{TriggerChanged, TriggerForm};
use crate::bots_page::{BotsPage, labels as page_labels};
use crate::focus::stays_inside;
use crate::parts::dialog::dialog_box;
use crate::parts::question::from_anywhere;
use crate::pull_requests::draw::{gray_button, main_button, note, other_button};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

pub(in crate::bots_page) struct NewStart {
    bot: BotId,
    hash: String,
    was_from_github: bool,
    trigger: Entity<TriggerForm>,
    trouble: Option<String>,
    is_saving: bool,
    focus: FocusHandle,
    focus_before: Option<FocusHandle>,
    _changes: Subscription,
}

impl NewStart {
    fn picked(&self, cx: &App) -> Option<NewTrigger> {
        let trigger = self.trigger.read(cx);
        let can_save = !self.is_saving && !trigger.is_ruled_out_by_its_mode();
        can_save.then(|| trigger.picked(cx))?
    }
}

impl BotsPage {
    pub(in crate::bots_page) fn change_what_starts_it(
        &mut self,
        window: &mut Window,
        cx: &mut Context<BotsPage>,
    ) {
        let bot = self.selected_bot();
        let Some((bot, fields)) = bot.and_then(|bot| Some((bot.id.clone(), fields_of(bot)?)))
        else {
            return;
        };
        let (mode, now, hash) = (fields.mode, fields.trigger.clone(), fields.hash.clone());
        let focus = cx.focus_handle();
        let focus_before = window.focused(cx);
        focus.focus(window, cx);
        let (connection, clock) = (self.connection.clone(), self.clock.clone());
        let trigger = cx.new(|cx| {
            TriggerForm::new(connection, clock, focus.clone(), window, cx).with_mode(mode)
        });
        trigger.update(cx, |trigger, cx| trigger.show(&now, window, cx));
        let changes = cx.subscribe(&trigger, |page, _, _: &TriggerChanged, cx| {
            if let Some(start) = &mut page.settings.new_start {
                start.trouble = None;
            }
            cx.notify();
        });
        self.settings.new_start = Some(NewStart {
            bot,
            hash,
            was_from_github: matches!(now, BotTrigger::Webhook { .. }),
            trigger,
            trouble: None,
            is_saving: false,
            focus,
            focus_before,
            _changes: changes,
        });
        cx.notify();
    }

    #[cfg(test)]
    pub(in crate::bots_page) fn start_it_from_github(
        &mut self,
        window: &mut Window,
        cx: &mut Context<BotsPage>,
    ) {
        self.change_what_starts_it(window, cx);
        let start = self.settings.new_start.as_ref();
        let form = start.expect("the dialog is closed").trigger.clone();
        let events = vec!["issues".to_string(), "issue_comment".to_string()];
        form.update(cx, |form, cx| {
            form.show(&BotTrigger::Webhook { events }, window, cx)
        });
    }

    fn start_it_as_before(&mut self, window: &mut Window, cx: &mut Context<BotsPage>) {
        let start = self.settings.new_start.take();
        if let Some(before) = start.and_then(|start| start.focus_before) {
            before.focus(window, cx);
        }
        cx.notify();
    }

    fn save_what_starts_it(&mut self, window: &mut Window, cx: &mut Context<BotsPage>) {
        let Some(start) = &mut self.settings.new_start else {
            return;
        };
        let Some(trigger) = start.picked(cx) else {
            return;
        };
        let comes_from_github = matches!(trigger, NewTrigger::Webhook { .. });
        let params = BotSaveParams {
            bot: start.bot.clone(),
            hash: start.hash.clone(),
            change: BotChange::Trigger(trigger),
        };
        start.is_saving = true;
        start.trouble = None;
        let form = start.trigger.entity_id();
        let saving = self
            .connection
            .update(cx, |connection, cx| connection.save_bot(params, cx));
        cx.spawn_in(window, async move |page, cx| {
            let saved = saving.await;
            page.update_in(cx, |page, window, cx| {
                let start = page.settings.new_start.as_ref();
                if start.is_some_and(|start| start.trigger.entity_id() == form) {
                    page.saved_what_starts_it(saved, comes_from_github, window, cx);
                }
                page.read(cx);
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn saved_what_starts_it(
        &mut self,
        saved: Result<BotSaved, CallError>,
        comes_from_github: bool,
        window: &mut Window,
        cx: &mut Context<BotsPage>,
    ) {
        let Some(start) = &mut self.settings.new_start else {
            return;
        };
        if let Err(error) = saved {
            start.is_saving = false;
            start.trouble = Some(page_labels::cant_do("save it", &error));
            return cx.notify();
        }
        let (bot, was_from_github) = (start.bot.clone(), start.was_from_github);
        self.start_it_as_before(window, cx);
        if comes_from_github {
            let secret = if was_from_github {
                Secret::Kept
            } else {
                Secret::New
            };
            self.show_the_steps(bot, secret, window, cx);
        }
    }

    pub(in crate::bots_page) fn new_start_dialog(
        &self,
        window: &Window,
        cx: &Context<BotsPage>,
    ) -> Option<AnyElement> {
        let start = self.settings.new_start.as_ref()?;
        let palette = cx.palette();
        let title = div()
            .text_role(TextRole::SectionTitle, cx)
            .text_color(hsla(palette.text))
            .child(labels::what_starts(&start.bot));
        let trouble = start.trouble.clone().map(|why| {
            note(why, palette.error, cx).debug_selector(|| "cant-save-what-starts-it".to_string())
        });
        let dialog = stays_inside(dialog_box("what-starts-it", WIDTH, cx), &start.focus)
            .track_focus(&start.focus)
            .on_action(
                cx.listener(|page, _: &Enter, window, cx| page.save_what_starts_it(window, cx)),
            )
            .on_key_down(cx.listener(|page, event: &KeyDownEvent, window, cx| {
                let start = page.settings.new_start.as_ref();
                let has_no_menu = start.is_some_and(|start| !start.trigger.read(cx).has_a_menu(cx));
                if event.keystroke.key == "escape" && has_no_menu {
                    cx.stop_propagation();
                    page.start_it_as_before(window, cx);
                }
            }))
            .child(title)
            .child(start.trigger.clone())
            .children(trouble)
            .child(self.answers_about_the_start(start, cx));
        Some(from_anywhere("what-starts-it-scrim", dialog, window, cx))
    }

    fn answers_about_the_start(&self, start: &NewStart, cx: &Context<BotsPage>) -> Div {
        let cancel = other_button("start-it-as-before", page_labels::CANCEL, cx)
            .on_click(cx.listener(|page, _, window, cx| page.start_it_as_before(window, cx)));
        let save = match start.picked(cx) {
            Some(_) => main_button("save-what-starts-it", labels::SAVE, cx)
                .on_click(cx.listener(|page, _, window, cx| page.save_what_starts_it(window, cx))),
            None => gray_button("save-what-starts-it", labels::SAVE, cx),
        };
        answers().child(cancel).child(save)
    }
}
