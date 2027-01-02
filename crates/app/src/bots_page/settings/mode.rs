use std::rc::Rc;

use gpui::{Context, Div, ParentElement};
use tako_protocol::agent::PermissionMode;
use tako_protocol::bot::setup::{BotChange, ReadsOthers};
use tako_protocol::bot::{Bot, BotFields};

use super::draw::section;
use super::{Setting, labels};
use crate::bots_page::BotsPage;
use crate::parts::radio_list::{OnPick, RadioRow, RowStyle, radio_list};
use crate::pull_requests::draw::note;
use crate::theme::TakoTheme;

pub(in crate::bots_page) const fn acts_without_you(mode: PermissionMode) -> bool {
    matches!(
        mode,
        PermissionMode::AutoReview | PermissionMode::FullAccess
    )
}

impl BotsPage {
    pub(super) fn mode_setting(
        &self,
        bot: &Bot,
        fields: &BotFields,
        cx: &Context<BotsPage>,
    ) -> Div {
        let reads_others = fields.reads_others.is_some();
        let rows = PermissionMode::ALL.map(|mode| {
            let is_off = acts_without_you(mode) && reads_others;
            RadioRow {
                label: mode.name().into(),
                detail: labels::what_a_mode_does(mode, is_off).into(),
                is_picked: mode == fields.mode,
                is_a_risk: acts_without_you(mode) && !is_off,
                can_pick: !is_off,
            }
        });
        let (page, now) = (cx.entity(), fields.mode);
        let on_pick: OnPick = Rc::new(move |place, _, cx| {
            let mode = PermissionMode::ALL[place];
            if mode != now {
                page.update(cx, |page, cx| {
                    page.change(Setting::Mode, BotChange::Mode(mode), cx)
                });
            }
        });
        let strangers = matches!(fields.reads_others, Some(ReadsOthers::ItsTrigger));
        section(labels::PERMISSION_MODE, cx)
            .child(radio_list("bot-mode", RowStyle::Ruled, rows, on_pick, cx))
            .children(strangers.then(|| note(labels::STRANGERS_CAN_WRITE, cx.palette().muted, cx)))
            .children(self.why_it_isnt_saved(&bot.id, Setting::Mode, cx))
    }
}
