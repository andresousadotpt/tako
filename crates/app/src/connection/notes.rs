use gpui::{Context, Task};
use tako_protocol::CallError;
use tako_protocol::index::{DocsSearchParams, DocsSearchResult};
use tako_protocol::note::{
    DeletedNote, Note, NoteCreateParams, NoteFindLinksParams, NoteFindLinksResult, NoteId,
    NoteLinkParams, NoteListFiltersResult, NoteListParams, NoteListResult, NoteSaveAnswerParams,
};

use super::Connection;

impl Connection {
    pub fn list_notes(
        &self,
        params: NoteListParams,
        at_least: usize,
        cx: &mut Context<Connection>,
    ) -> Task<Result<NoteListResult, CallError>> {
        self.call(cx, move |takod| {
            let mut listed = takod.list_notes(&params)?;
            while listed.notes.len() < at_least.min(listed.matches as usize) {
                let more = takod.list_notes(&NoteListParams {
                    offset: params.offset + listed.notes.len() as u32,
                    ..params.clone()
                })?;
                if more.notes.is_empty() {
                    break;
                }
                listed.notes.extend(more.notes);
            }
            Ok(listed)
        })
    }

    pub fn list_note_filters(
        &self,
        cx: &mut Context<Connection>,
    ) -> Task<Result<NoteListFiltersResult, CallError>> {
        self.call(cx, |takod| takod.list_note_filters())
    }

    pub fn get_note(
        &self,
        note: NoteId,
        cx: &mut Context<Connection>,
    ) -> Task<Result<Note, CallError>> {
        self.call(cx, move |takod| takod.get_note(&note))
    }

    pub fn create_note(
        &self,
        params: NoteCreateParams,
        cx: &mut Context<Connection>,
    ) -> Task<Result<Note, CallError>> {
        self.call(cx, move |takod| takod.create_note(&params))
    }

    pub fn find_note_links(
        &self,
        params: NoteFindLinksParams,
        cx: &mut Context<Connection>,
    ) -> Task<Result<NoteFindLinksResult, CallError>> {
        self.call(cx, move |takod| takod.find_note_links(&params))
    }

    pub fn link_note(
        &self,
        params: NoteLinkParams,
        cx: &mut Context<Connection>,
    ) -> Task<Result<Note, CallError>> {
        self.call(cx, move |takod| takod.link_note(&params))
    }

    pub fn delete_note(
        &self,
        note: NoteId,
        cx: &mut Context<Connection>,
    ) -> Task<Result<DeletedNote, CallError>> {
        self.call(cx, move |takod| takod.delete_note(&note))
    }

    pub fn restore_note(
        &self,
        deleted: DeletedNote,
        cx: &mut Context<Connection>,
    ) -> Task<Result<Note, CallError>> {
        self.call(cx, move |takod| takod.restore_note(&deleted))
    }

    pub fn search_docs(
        &self,
        params: DocsSearchParams,
        cx: &mut Context<Connection>,
    ) -> Task<Result<DocsSearchResult, CallError>> {
        self.call(cx, move |takod| takod.search_docs(&params))
    }

    pub fn save_answer(
        &self,
        params: NoteSaveAnswerParams,
        cx: &mut Context<Connection>,
    ) -> Task<Result<Note, CallError>> {
        self.call(cx, move |takod| takod.save_answer(&params))
    }
}
