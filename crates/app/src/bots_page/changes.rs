use gpui::{
    AnyElement, App, AppContext, Context, Div, Entity, InteractiveElement, IntoElement,
    ParentElement, StatefulInteractiveElement, Styled, Subscription, div, px,
};
use tako_protocol::bot::BotRun;
use tako_protocol::session::SessionInfo;

use super::{BotsPage, InANarrowWindow, labels};
use crate::editor::view::OpenInEditor;
use crate::labels::{NO_CHANGES, NO_CHANGES_MEANS};
use crate::parts::empty_tab::empty_tab;
use crate::pull_requests::draw::{blue_text, note, other_button};
use crate::session_view::AskAnAgent;
use crate::story_list::Entry;
use crate::story_view::StoryView;
use crate::theme::{TakoTheme, hsla};
use crate::unlisted_changes::{older_changes_band, unlisted_changes};

const BAR: f32 = 40.;

pub struct OpenABotsFile {
    pub run: Box<BotRun>,
    pub file: OpenInEditor,
}

pub(super) struct Changes {
    run: BotRun,
    story: Entity<StoryView>,
    loaded_for: Option<u64>,
    _subscriptions: [Subscription; 3],
}

pub(super) fn has_changes(run: &BotRun) -> bool {
    let changes = run.work.as_ref().and_then(|work| work.changes.as_ref());
    changes.is_some_and(|changes| changes.files > 0)
}

impl BotsPage {
    pub fn show_the_changes(&mut self, run: BotRun, cx: &mut Context<BotsPage>) {
        let connection = self.connection.clone();
        let story = cx.new(|cx| StoryView::new(connection, cx));
        let subscriptions = [
            cx.observe(&story, |_, _, cx| cx.notify()),
            cx.subscribe(&story, |_, _, ask: &AskAnAgent, cx| cx.emit(ask.clone())),
            cx.subscribe(&story, |page, _, file: &OpenInEditor, cx| {
                if let Some(changes) = &page.changes {
                    let run = Box::new(changes.run.clone());
                    let file = file.clone();
                    cx.emit(OpenABotsFile { run, file });
                }
            }),
        ];
        story.update(cx, |story, cx| story.show(Some(run.run.clone()), cx));
        self.narrow = InANarrowWindow::TheBot;
        self.changes = Some(Changes {
            run,
            story,
            loaded_for: None,
            _subscriptions: subscriptions,
        });
        self.load_what_it_changed(cx);
        cx.notify();
    }

    pub(super) fn close_the_changes(&mut self, cx: &mut Context<BotsPage>) {
        if let Some(changes) = self.changes.take() {
            changes.story.update(cx, |story, cx| story.show(None, cx));
            cx.notify();
        }
    }

    pub(super) fn load_what_it_changed(&mut self, cx: &mut Context<BotsPage>) {
        let generation = self.connection.read(cx).generation();
        let is_connected = self.is_connected(cx);
        let Some(changes) = &mut self.changes else {
            return;
        };
        if !is_connected || changes.loaded_for == Some(generation) {
            return;
        }
        changes.loaded_for = Some(generation);
        let run = changes.run.run.clone();
        self.connection
            .update(cx, |connection, cx| connection.load_session(run, cx))
            .detach();
    }

    pub(super) fn show_the_changes_button(
        &self,
        run: &BotRun,
        cx: &Context<BotsPage>,
    ) -> Option<AnyElement> {
        has_changes(run).then(|| {
            let run = run.clone();
            other_button("show-the-changes", labels::SHOW_THE_CHANGES, cx)
                .on_click(cx.listener(move |page, _, _, cx| page.show_the_changes(run.clone(), cx)))
                .into_any_element()
        })
    }

    pub(super) fn what_it_changed(&self, changes: &Changes, cx: &Context<BotsPage>) -> Div {
        let live = self.connection.read(cx).live_sessions();
        let info = live.session(&changes.run.run).map(|live| live.info());
        div()
            .debug_selector(|| "bot-changes".to_string())
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .child(self.bar_over_the_changes(changes, cx))
            .children(older_changes_band(&changes.story, info, cx))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .child(changes.body(info, cx)),
            )
    }

    fn bar_over_the_changes(&self, changes: &Changes, cx: &Context<BotsPage>) -> Div {
        let palette = cx.palette();
        let back = blue_text("back-to-the-report", labels::BACK_TO_THE_REPORT, cx)
            .on_click(cx.listener(|page, _, _, cx| page.close_the_changes(cx)));
        let files = changes.story.read(cx).list().file_count();
        let when = labels::when_and_how_many_files(&changes.run, files, &self.now());
        div()
            .flex()
            .flex_none()
            .items_center()
            .justify_between()
            .h(px(BAR))
            .px(px(24.))
            .border_b_1()
            .border_color(hsla(palette.border))
            .child(back)
            .child(note(when, palette.muted, cx))
    }
}

impl Changes {
    pub fn story(&self) -> &Entity<StoryView> {
        &self.story
    }

    fn body(&self, info: Option<&SessionInfo>, cx: &App) -> AnyElement {
        if let Some(unlisted) = unlisted_changes(&self.story, info, cx) {
            return unlisted;
        }
        if self.are_gone(cx) {
            let deleted = labels::what_was_deleted(&self.run);
            return empty_tab(labels::CHANGES_ARE_GONE, deleted, Vec::new(), cx)
                .items_center()
                .debug_selector(|| "bot-changes-are-gone".to_string())
                .into_any_element();
        }
        if self.story.read(cx).has_no_changes() {
            return empty_tab(NO_CHANGES, NO_CHANGES_MEANS, Vec::new(), cx)
                .items_center()
                .into_any_element();
        }
        div()
            .flex_1()
            .min_h_0()
            .child(self.story.clone())
            .into_any_element()
    }

    fn are_gone(&self, cx: &App) -> bool {
        let entries = self.story.read(cx).list().entries();
        let all_gone = entries.iter().all(|entry| matches!(entry, Entry::Gone(_)));
        all_gone && !entries.is_empty()
    }
}
