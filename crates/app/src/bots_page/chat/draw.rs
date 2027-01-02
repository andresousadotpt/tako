use std::path::Path;

use gpui::{
    AnyElement, App, Context, Div, InteractiveElement, IntoElement, ParentElement, Pixels,
    StyleRefinement, Styled, WeakEntity, div, px,
};
use gpui_base::ElementExt;
use gpui_component::message_scroller::MessageScroller;
use tako_app::transcript::{Entry, Transcript};
use tako_protocol::bot::{Bot, BotContent, BotRun, StartedBy};

use super::Row;
use crate::bots_page::{BotsPage, labels};
use crate::editor::folders::SessionFolders;
use crate::entry_rows::{EntryRow, what_an_agent_did};
use crate::path_link::PathLinks;
use crate::pull_requests::draw::note;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};
use crate::transcript_view::{ROW_GAP, you};

const WIDTH: f32 = 616.;
const GAP_BETWEEN_TOOL_CALLS: Pixels = px(10.);

impl BotsPage {
    pub(in crate::bots_page) fn chat(&self, cx: &Context<BotsPage>) -> impl IntoElement + use<> {
        let page = cx.entity().downgrade();
        div()
            .debug_selector(|| "bot-chat".to_string())
            .flex_1()
            .min_h_0()
            .size_full()
            .child(
                MessageScroller::new(
                    "bot-chat",
                    self.chat.scroller.clone(),
                    move |place, _, cx| {
                        let row = page.update(cx, |page, cx| page.row_of_the_chat(place, cx));
                        row.ok()
                            .flatten()
                            .unwrap_or_else(|| div().into_any_element())
                    },
                )
                .with_list_style(
                    StyleRefinement::default()
                        .pt(px(24.))
                        .pb(ROW_GAP)
                        .px(px(24.)),
                )
                .with_row_style(StyleRefinement::default().pb_0())
                .size_full(),
            )
            .contain_text_selection("bot-chat-text")
    }

    fn row_of_the_chat(&self, place: usize, cx: &Context<BotsPage>) -> Option<AnyElement> {
        let bot = self.selected_bot()?;
        let rows = &self.chat.shown.as_ref()?.rows;
        let row = *rows.get(place)?;
        let shown = match row {
            Row::Goal => self.what_to_know(bot, cx)?.into_any_element(),
            Row::Started => self.started_line(self.shown_run()?, cx),
            Row::FirstMessage => first_message(self.shown_run()?, cx)?,
            Row::Entry(index) => self.entry(index, cx)?,
            Row::CantLoad => {
                let why = self.chat.cant_load.clone()?;
                let line = note(why, cx.palette().error, cx);
                line.debug_selector(|| "cant-load-the-run".to_string())
                    .into_any_element()
            }
            Row::End => self.end_of(bot, self.shown_run()?, cx)?,
        };
        let gap = match place {
            0 => px(0.),
            _ if self.are_tool_calls(rows[place - 1], row, cx) => GAP_BETWEEN_TOOL_CALLS,
            _ => ROW_GAP,
        };
        let shown = div()
            .debug_selector(move || format!("chat-row-{place}"))
            .w_full()
            .max_w(px(WIDTH))
            .mx_auto()
            .child(shown);
        Some(div().pt(gap).child(shown).into_any_element())
    }

    fn what_to_know(&self, bot: &Bot, cx: &Context<BotsPage>) -> Option<Div> {
        let BotContent::Fields(fields) = &bot.content else {
            return None;
        };
        let shown = div()
            .flex()
            .flex_col()
            .gap(px(16.))
            .children(self.missing_server_box(bot, cx))
            .child(self.goal_card(bot, fields, cx));
        Some(shown)
    }

    fn started_line(&self, run: &BotRun, cx: &App) -> AnyElement {
        div()
            .debug_selector(|| "run-started".to_string())
            .flex()
            .justify_center()
            .text_role(TextRole::Detail, cx)
            .text_color(hsla(cx.palette().faint))
            .child(labels::when_and_why(run, &self.now()))
            .into_any_element()
    }

    fn transcript<'a>(&self, cx: &'a App) -> Option<&'a Transcript> {
        let live = self.live_run(cx)?;
        let own = &live.info().arms.first()?.arm;
        Some(live.arm(own)?.transcript())
    }

    fn are_tool_calls(&self, before: Row, row: Row, cx: &App) -> bool {
        let is_one = |row: Row| match row {
            Row::Entry(index) => {
                let entries = self.transcript(cx).map(Transcript::entries);
                matches!(entries.and_then(|all| all.get(index)), Some(Entry::Tool(_)))
            }
            _ => false,
        };
        is_one(before) && is_one(row)
    }

    fn entry(&self, index: usize, cx: &Context<BotsPage>) -> Option<AnyElement> {
        let entry = self.transcript(cx)?.entries().get(index)?;
        if let Entry::You(text) = entry {
            return Some(you(("your-message", index), text.clone(), cx));
        }
        let work = self.shown_run()?.work.as_ref();
        let worktree = work.map_or(Path::new(""), |work| &work.folder);
        let (view, folders) = (WeakEntity::new_invalid(), SessionFolders::default());
        let row = EntryRow {
            index,
            is_open: self.chat.open_entries.contains(&index),
            toggle: self.toggles_an_entry(cx),
            worktree,
            links: PathLinks {
                view: &view,
                folders: &folders,
                worktree,
                entry: index,
            },
        };
        what_an_agent_did(entry, &row, cx)
    }
}

fn first_message(run: &BotRun, cx: &App) -> Option<AnyElement> {
    let StartedBy::Message { text } = &run.started_by else {
        return None;
    };
    Some(you("your-first-message", text.clone(), cx))
}
