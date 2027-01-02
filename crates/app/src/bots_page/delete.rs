use gpui::{AnyElement, Context, FocusHandle, StatefulInteractiveElement, Window};
use tako_protocol::bot::BotId;

use super::{BotsPage, labels};
use crate::parts::question::{QuestionDialog, question_dialog};
use crate::pull_requests::draw::{main_button, other_button};

const WIDTH: f32 = 386.;

pub(super) struct Deleting {
    bot: BotId,
    focus: FocusHandle,
    focus_before: Option<FocusHandle>,
}

impl BotsPage {
    pub(super) fn ask_to_delete(
        &mut self,
        bot: BotId,
        window: &mut Window,
        cx: &mut Context<BotsPage>,
    ) {
        let focus = cx.focus_handle();
        let focus_before = window.focused(cx);
        focus.focus(window, cx);
        self.deleting = Some(Deleting {
            bot,
            focus,
            focus_before,
        });
        cx.notify();
    }

    fn close_the_question(
        &mut self,
        window: &mut Window,
        cx: &mut Context<BotsPage>,
    ) -> Option<BotId> {
        let deleting = self.deleting.take()?;
        if let Some(before) = &deleting.focus_before {
            before.focus(window, cx);
        }
        cx.notify();
        Some(deleting.bot)
    }

    fn delete(&mut self, window: &mut Window, cx: &mut Context<BotsPage>) {
        let Some(bot) = self.close_the_question(window, cx) else {
            return;
        };
        let deleting = self
            .connection
            .update(cx, |connection, cx| connection.delete_bot(bot.clone(), cx));
        self.say_if_it_fails(bot, "delete it", deleting, cx);
    }

    pub(super) fn delete_question(
        &self,
        window: &Window,
        cx: &Context<BotsPage>,
    ) -> Option<AnyElement> {
        let deleting = self.deleting.as_ref()?;
        let repo = deleting.bot.repo.as_ref();
        let repo = repo.map(|repo| self.name_of(repo, cx));
        let cancel = other_button("keep-the-bot", labels::CANCEL, cx).on_click(cx.listener(
            |page, _, window, cx| {
                page.close_the_question(window, cx);
            },
        ));
        let delete = main_button("delete-for-good", labels::DELETE, cx)
            .on_click(cx.listener(|page, _, window, cx| page.delete(window, cx)));
        let question = QuestionDialog {
            id: "delete-bot",
            width: WIDTH,
            title: labels::delete_question(&deleting.bot).into(),
            text: labels::what_delete_removes(repo.as_deref()).into(),
            rows: None,
            buttons: vec![cancel, delete],
        };
        let page = cx.entity();
        let on_escape = move |window: &mut Window, cx: &mut gpui::App| {
            page.update(cx, |page, cx| {
                page.close_the_question(window, cx);
            });
        };
        Some(question_dialog(
            question,
            &deleting.focus,
            on_escape,
            window,
            cx,
        ))
    }
}
