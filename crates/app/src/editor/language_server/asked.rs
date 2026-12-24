use futures::channel::oneshot;
use gpui::{App, AsyncApp, Context, SharedString, WeakEntity};
use gpui_component::Rope;
use gpui_component::input::RopeExt;
use tako_protocol::language_server::{ServerState, TextPlace};

use super::places::place_at;
use crate::editor::open_files::FileKey;
use crate::editor::view::EditorView;

#[derive(Clone)]
pub struct AskedAt {
    pub(super) file: FileKey,
    pub(super) name: SharedString,
    pub(super) offset: usize,
    pub(super) word_starts_at: TextPlace,
    pub(super) text: Rope,
    edits_seen: u64,
}

impl AskedAt {
    pub(super) fn word_start(&self) -> usize {
        let word = self.text.word_range(self.offset);
        word.map_or(self.offset, |word| word.start)
    }
}

pub enum AfterNoAnswer {
    AskAgain,
    Failed,
    NotNow,
}

pub async fn after_no_answer(
    view: &WeakEntity<EditorView>,
    asked: &AskedAt,
    says_that_it_waits: impl Fn(&mut EditorView, &mut Context<EditorView>),
    cx: &mut AsyncApp,
) -> AfterNoAnswer {
    let mut was_reading = false;
    while let Ok(Some(changed)) = view.update(cx, |view, cx| {
        view.is_reading_the_repo(asked, cx).then(|| {
            says_that_it_waits(view, cx);
            view.when_takod_says_more()
        })
    }) {
        was_reading = true;
        if changed.await.is_err() {
            return AfterNoAnswer::NotNow;
        }
    }
    let could_answer = view.read_with(cx, |view, cx| view.could_answer(asked, cx));
    match could_answer {
        _ if was_reading => AfterNoAnswer::AskAgain,
        Ok(true) => AfterNoAnswer::Failed,
        Ok(false) | Err(_) => AfterNoAnswer::NotNow,
    }
}

impl EditorView {
    pub(super) fn under_the_mouse_or_at_the_caret(&self, cx: &App) -> usize {
        let hovered = self.language.hover.as_ref().map(|card| card.word.start);
        let caret = self
            .shown_file()
            .map(|file| file.text.read(cx).cursor())
            .unwrap_or_default();
        hovered.unwrap_or(caret)
    }

    pub(super) fn asked_at(&self, offset: usize, cx: &App) -> Option<AskedAt> {
        let file = self.shown_file()?;
        let edits_seen = self.shown_link()?.sync.edits_seen();
        let text = file.now(cx);
        let word = text.word_range(offset).unwrap_or(offset..offset);
        Some(AskedAt {
            file: file.key.clone(),
            name: text.slice(word.clone()).to_string().into(),
            offset,
            word_starts_at: place_at(&text, word.start),
            text,
            edits_seen,
        })
    }

    fn is_reading_the_repo(&self, asked: &AskedAt, cx: &App) -> bool {
        self.state_for(asked, cx) == Some(ServerState::Starting)
    }

    fn when_takod_says_more(&mut self) -> oneshot::Receiver<()> {
        let (changed, when_changed) = oneshot::channel();
        self.language.wait_for_takod.push(changed);
        when_changed
    }

    fn state_for(&self, asked: &AskedAt, cx: &App) -> Option<ServerState> {
        Some(self.server_of(&asked.file.path, cx)?.state)
    }

    fn could_answer(&self, asked: &AskedAt, cx: &App) -> bool {
        let answers = matches!(
            self.state_for(asked, cx),
            Some(ServerState::Running | ServerState::Stopped | ServerState::Failed)
        );
        answers && self.language.shown.is_connected
    }

    pub(super) fn has_stopped(&self, asked: &AskedAt, cx: &App) -> bool {
        self.state_for(asked, cx) == Some(ServerState::Failed)
    }

    pub(super) fn will_answer(&self, asked: &AskedAt, cx: &App) -> bool {
        matches!(
            self.state_for(asked, cx),
            Some(ServerState::Starting | ServerState::Running | ServerState::Stopped)
        )
    }

    pub(super) fn still_asks(&self, asked: &AskedAt, cx: &App) -> bool {
        let is_same_text = self
            .shown_link()
            .is_some_and(|link| link.sync.edits_seen() == asked.edits_seen);
        let is_same_place = self
            .shown_file()
            .is_some_and(|file| file.text.read(cx).cursor() == asked.offset);
        is_same_text && is_same_place && self.shows(&asked.file)
    }

    pub(super) fn start_a_failed_server(
        &mut self,
        asked: &AskedAt,
        cx: &mut Context<EditorView>,
    ) -> Option<gpui::Task<()>> {
        let link = self.language.links.get(&asked.file.path);
        let server = link.and_then(|link| link.server.clone());
        let has_stopped = self.has_stopped(asked, cx);
        server
            .filter(|_| has_stopped)
            .map(|server| self.start_the_server(server, cx))
    }
}
