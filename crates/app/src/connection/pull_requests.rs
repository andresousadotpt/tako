use std::path::PathBuf;
use std::time::Duration;

use futures::future::OptionFuture;
use gpui::{Context, Task};
use tako_protocol::git_host::{GitHostSetParams, HostType};
use tako_protocol::pull_request::link::PullRequestLink;
use tako_protocol::pull_request::{
    DeleteWorktreeParams, Draft, DraftChange, KeepWorktreeParams, PullRequestEditParams,
    PullRequestOpenParams, PullRequests,
};
use tako_protocol::session::ConfirmedWorktree;
use tako_protocol::storage::RepoId;
use tako_protocol::types::{Empty, SessionId};
use tako_protocol::{CallError, RpcError};

use super::Connection;
use crate::pull_requests::flow::{PlainTextToken, PushFlow, Refusal};
use crate::shown_notes;

const TOKEN_IN_PLAIN_TEXT: &str = "said_that_a_token_is_in_plain_text_for_";
const YOU_STOPPED_TYPING: Duration = Duration::from_millis(600);

impl Connection {
    pub fn push_flow(&self, session: &SessionId) -> Option<&PushFlow> {
        self.push_flows.get(session)
    }

    pub fn refuses_every_push(&self) -> bool {
        self.refuses_every_push || self.refuses_every_terminal
    }

    fn flow_mut(&mut self, session: &SessionId) -> &mut PushFlow {
        self.push_flows.entry(session.clone()).or_default()
    }

    pub(super) fn start_the_push_flows_over(&mut self) {
        self.refuses_every_push = false;
        self.push_flows.values_mut().for_each(PushFlow::reconnect);
    }

    pub(super) fn pull_requests_changed(
        &mut self,
        changed: PullRequests,
        cx: &mut Context<Connection>,
    ) {
        let session = changed.session.clone();
        self.flow_mut(&session).hear(changed);
        cx.notify();
    }

    pub(super) fn forget_approvals_of_working_sessions(&mut self) {
        for (session, flow) in &mut self.push_flows {
            let live = self.live.session(session);
            if live.is_some_and(|live| live.info().arms.iter().any(|arm| arm.in_turn)) {
                flow.forget_the_approval();
            }
        }
    }

    pub fn read_pull_request(
        &mut self,
        link: PullRequestLink,
        cx: &mut Context<Connection>,
    ) -> Task<Result<SessionId, CallError>> {
        let opening = self.call(cx, move |takod| {
            let read = takod.read_pull_request(&link)?;
            Ok(read.session)
        });
        self.opened_session(opening, cx)
    }

    pub fn read_pull_request_again(
        &mut self,
        session: SessionId,
        folder: Option<PathBuf>,
        cx: &mut Context<Connection>,
    ) -> Task<Result<Empty, CallError>> {
        self.call(cx, move |takod| {
            takod.read_pull_request_again(&session, folder)
        })
    }

    pub fn show_new_commits(
        &mut self,
        session: SessionId,
        cx: &mut Context<Connection>,
    ) -> Task<Result<Empty, CallError>> {
        self.call(cx, move |takod| takod.show_new_commits(&session))
    }

    pub fn read_pull_requests(
        &mut self,
        session: SessionId,
        cx: &mut Context<Connection>,
    ) -> Task<Result<(), CallError>> {
        let heard = self.flow_mut(&session).heard();
        let reading = session.clone();
        let read = self.call(cx, move |takod| takod.pull_requests(&reading));
        let generation = self.generation;
        cx.spawn(async move |this, cx| {
            let read = read.await;
            this.update(cx, |connection, cx| {
                if connection.generation != generation {
                    return Err(CallError::Closed);
                }
                connection.flow_mut(&session).take_answer(read?, heard);
                cx.notify();
                Ok(())
            })
            .unwrap_or(Err(CallError::Closed))
        })
    }

    pub fn change_push_flow(
        &mut self,
        session: &SessionId,
        change: impl FnOnce(&mut PushFlow),
        cx: &mut Context<Connection>,
    ) {
        change(self.flow_mut(session));
        cx.notify();
    }

    pub fn type_the_summary(
        &mut self,
        session: SessionId,
        text: String,
        cx: &mut Context<Connection>,
    ) {
        self.flow_mut(&session).type_summary(text);
        self.send_draft_edits_soon(session, cx);
        cx.notify();
    }

    pub fn type_a_title(
        &mut self,
        session: SessionId,
        worktree: PathBuf,
        title: String,
        cx: &mut Context<Connection>,
    ) {
        self.flow_mut(&session).type_title(worktree, title);
        self.send_draft_edits_soon(session, cx);
        cx.notify();
    }

    pub fn type_a_commit_message(
        &mut self,
        session: SessionId,
        worktree: PathBuf,
        text: String,
        cx: &mut Context<Connection>,
    ) {
        self.flow_mut(&session)
            .type_a_commit_message(worktree, text);
        self.send_draft_edits_soon(session, cx);
        cx.notify();
    }

    fn send_draft_edits_soon(&mut self, session: SessionId, cx: &mut Context<Connection>) {
        let sending = session.clone();
        let soon = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(YOU_STOPPED_TYPING).await;
            this.update(cx, |connection, cx| {
                connection.send_draft_edits(sending, cx).detach();
            })
            .ok();
        });
        self.flow_mut(&session).send_soon(soon);
    }

    pub fn include_in_the_push(
        &mut self,
        session: SessionId,
        worktree: PathBuf,
        included: bool,
        cx: &mut Context<Connection>,
    ) {
        self.flow_mut(&session).include(worktree, included);
        self.send_draft_edits(session, cx).detach();
        cx.notify();
    }

    pub fn merge_in_this_order(
        &mut self,
        session: SessionId,
        worktrees: Vec<PathBuf>,
        cx: &mut Context<Connection>,
    ) {
        self.flow_mut(&session).merge_in_this_order(worktrees);
        self.send_draft_edits(session, cx).detach();
        cx.notify();
    }

    pub fn send_draft_edits(
        &mut self,
        session: SessionId,
        cx: &mut Context<Connection>,
    ) -> Task<Result<(), CallError>> {
        let turn = self.flow_mut(&session).edit_turn();
        let generation = self.generation;
        cx.spawn(async move |this, cx| {
            let _turn = turn.lock().await;
            loop {
                let next = this.update(cx, |connection, cx| {
                    if connection.generation != generation {
                        return Err(CallError::Closed);
                    }
                    let change = connection.flow_mut(&session).next_edit();
                    Ok(change.map(|change| connection.send_draft_edit(&session, change, cx)))
                });
                match next.unwrap_or(Err(CallError::Closed))? {
                    Some(sending) => sending.await?,
                    None => return Ok(()),
                }
            }
        })
    }

    fn send_draft_edit(
        &mut self,
        session: &SessionId,
        change: DraftChange,
        cx: &mut Context<Connection>,
    ) -> Task<Result<(), CallError>> {
        let heard = self.flow_mut(session).heard();
        let params = PullRequestEditParams {
            session: session.clone(),
            change,
        };
        let sent = params.clone();
        let edit = self.call(cx, move |takod| takod.edit_pull_requests(&sent));
        let generation = self.generation;
        cx.spawn(async move |this, cx| {
            let edited = edit.await;
            this.update(cx, |connection, cx| {
                if connection.generation != generation {
                    return Err(CallError::Closed);
                }
                connection.note_whether_pushes_work(&edited);
                let no_push_works = connection.refuses_every_push;
                let flow = connection.flow_mut(&params.session);
                cx.notify();
                match edited {
                    Ok(state) => {
                        flow.edit_is_sent(&params.change);
                        flow.take_answer(state, heard);
                        Ok(())
                    }
                    Err(error) if no_push_works => {
                        flow.stop();
                        Err(error)
                    }
                    Err(error) => {
                        flow.fail(error.to_string());
                        Err(error)
                    }
                }
            })
            .unwrap_or(Err(CallError::Closed))
        })
    }

    fn note_whether_pushes_work<T>(&mut self, answer: &Result<T, CallError>) {
        let refused = RpcError::system_protection_is_off_for_pushes();
        self.refuses_every_push = matches!(answer, Err(CallError::Rpc(error)) if *error == refused);
    }

    pub fn review_the_push(&mut self, session: SessionId, cx: &mut Context<Connection>) {
        self.read_then(session, Connection::check_then_review, cx);
    }

    pub fn open_more_prs(&mut self, session: SessionId, cx: &mut Context<Connection>) {
        let flow = self.flow_mut(&session);
        if !flow.is_busy() {
            flow.take_back_every_left_out_repo();
            self.review_the_push(session, cx);
        }
    }

    pub fn cancel_the_push(&mut self, session: SessionId, cx: &mut Context<Connection>) {
        self.flow_mut(&session).cancel();
        self.send_draft_edits(session, cx).detach();
        cx.notify();
    }

    fn check_then_review(&mut self, session: SessionId, cx: &mut Context<Connection>) {
        let no_push_works = self.refuses_every_push();
        let flow = self.flow_mut(&session);
        flow.forget_the_approval();
        if no_push_works {
            flow.review();
            return;
        }
        if let Some(problem) = flow.host_problem() {
            flow.refuse_before_the_card(problem);
            return;
        }
        let worktrees = flow.one_worktree_per_host();
        let (a_pr_can_change, heard) = (flow.a_pr_can_change_on_the_host(), flow.heard());
        let checks: Vec<_> = worktrees
            .into_iter()
            .map(|worktree| self.call(cx, move |takod| takod.check_git_host(&worktree)))
            .collect();
        let ended = a_pr_can_change.then(|| {
            let session = session.clone();
            self.call(cx, move |takod| takod.check_ended(&session))
        });
        let generation = self.generation;
        cx.spawn(async move |this, cx| {
            let checks = futures::future::join_all(checks);
            let (checked, ended) = futures::join!(checks, OptionFuture::from(ended));
            this.update(cx, |connection, cx| {
                if connection.generation != generation {
                    return;
                }
                let mut errors = checked.iter().filter_map(|check| check.as_ref().err());
                let flow = connection.flow_mut(&session);
                if let Some(Ok(state)) = ended {
                    flow.take_answer(state, heard);
                }
                match errors.find_map(Refusal::before_the_card) {
                    Some(refusal) => flow.refuse_before_the_card(refusal),
                    None => {
                        flow.review();
                        let checked = checked.iter().filter_map(|check| check.as_ref().ok());
                        let tokens = checked.filter_map(PlainTextToken::of).collect();
                        connection.warn_once_about(&session, tokens, cx);
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn warn_once_about(
        &mut self,
        session: &SessionId,
        mut tokens: Vec<PlainTextToken>,
        cx: &mut Context<Connection>,
    ) {
        let note = |token: &PlainTextToken| format!("{TOKEN_IN_PLAIN_TEXT}{}", token.host);
        tokens.retain(|token| !shown_notes::was_shown(&note(token), cx));
        for token in &tokens {
            shown_notes::remember(note(token), cx);
        }
        self.flow_mut(session).warn_about(tokens);
    }

    pub fn pick_the_host(
        &mut self,
        session: SessionId,
        worktree: PathBuf,
        host_type: HostType,
        cx: &mut Context<Connection>,
    ) {
        if !self.flow_mut(&session).start() {
            return;
        }
        cx.notify();
        let params = GitHostSetParams {
            folder: worktree,
            host_type: Some(host_type),
            base_remote: None,
        };
        let setting = self.call(cx, move |takod| takod.set_git_host(&params));
        let generation = self.generation;
        cx.spawn(async move |this, cx| {
            let set = setting.await;
            this.update(cx, |connection, cx| {
                if connection.generation != generation {
                    return;
                }
                let flow = connection.flow_mut(&session);
                match set {
                    Ok(_) => {
                        flow.stop();
                        connection.review_the_push(session, cx);
                    }
                    Err(error) => flow.fail(error.to_string()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn leave_out(&mut self, session: SessionId, repo: &RepoId, cx: &mut Context<Connection>) {
        self.flow_mut(&session).leave_out(repo);
        self.review_the_push(session, cx);
    }

    pub fn look_for_a_remote(
        &mut self,
        session: SessionId,
        worktree: PathBuf,
        cx: &mut Context<Connection>,
    ) {
        self.read_then(
            session,
            move |connection, session, cx| {
                if connection.flow_mut(&session).has_a_usable_remote(&worktree) {
                    connection.include_in_the_push(session.clone(), worktree, true, cx);
                    connection.check_then_review(session, cx);
                } else {
                    connection.flow_mut(&session).stop();
                }
            },
            cx,
        );
    }

    pub fn try_the_push_again(
        &mut self,
        session: SessionId,
        passed_secrets: Vec<String>,
        cx: &mut Context<Connection>,
    ) {
        self.read_then(
            session,
            |connection, session, cx| {
                let flow = connection.flow_mut(&session);
                match flow.draft().filter(|_| flow.can_go_on()) {
                    Some(shown) => {
                        connection.open_what_you_saw(session, shown, passed_secrets, cx);
                    }
                    None => connection.check_then_review(session, cx),
                }
            },
            cx,
        );
    }

    pub fn push_and_open(
        &mut self,
        session: SessionId,
        shown: Draft,
        cx: &mut Context<Connection>,
    ) {
        let flow = self.flow_mut(&session);
        if flow.has_the_revision_of(&shown) && flow.start() {
            cx.notify();
            self.open_what_you_saw(session, shown, Vec::new(), cx);
        }
    }

    fn read_then(
        &mut self,
        session: SessionId,
        then: impl FnOnce(&mut Connection, SessionId, &mut Context<Connection>) + 'static,
        cx: &mut Context<Connection>,
    ) {
        if !self.flow_mut(&session).start() {
            return;
        }
        cx.notify();
        let saving = self.send_draft_edits(session.clone(), cx);
        let generation = self.generation;
        cx.spawn(async move |this, cx| {
            saving.await.ok();
            let reading = this.update(cx, |connection, cx| {
                connection.read_pull_requests(session.clone(), cx)
            });
            let Ok(reading) = reading else {
                return;
            };
            let read = reading.await;
            this.update(cx, |connection, cx| {
                if connection.generation != generation {
                    return;
                }
                match read {
                    Ok(()) => then(connection, session, cx),
                    Err(error) => connection.flow_mut(&session).fail_to_read(&error),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn open_what_you_saw(
        &mut self,
        session: SessionId,
        shown: Draft,
        passed_secrets: Vec<String>,
        cx: &mut Context<Connection>,
    ) {
        let edits = self.send_draft_edits(session.clone(), cx);
        cx.spawn(async move |this, cx| {
            let edited = edits.await;
            let opening = this.update(cx, |connection, cx| {
                let flow = connection.flow_mut(&session);
                if edited.is_err() || !flow.is_still(&shown) {
                    flow.stop();
                    cx.notify();
                    return None;
                }
                flow.approve(shown);
                let revision = flow.latest()?.draft.revision;
                let params = PullRequestOpenParams {
                    session,
                    revision,
                    passed_secrets,
                };
                Some(connection.open_pull_requests(params, cx))
            });
            if let Ok(Some(opening)) = opening {
                opening.await;
            }
        })
        .detach();
    }

    pub fn keep_a_worktree(
        &mut self,
        session: SessionId,
        worktree: PathBuf,
        cx: &mut Context<Connection>,
    ) {
        let params = KeepWorktreeParams {
            session: session.clone(),
            worktree,
        };
        let keeping = self.call(cx, move |takod| takod.keep_worktree(&params));
        self.take_the_answer(session, keeping, cx);
    }

    pub fn delete_a_worktree(
        &mut self,
        session: SessionId,
        discard: ConfirmedWorktree,
        cx: &mut Context<Connection>,
    ) {
        let params = DeleteWorktreeParams {
            session: session.clone(),
            discard,
        };
        let deleting = self.call(cx, move |takod| takod.delete_worktree(&params));
        self.take_the_answer(session, deleting, cx);
    }

    pub fn check_the_summary(
        &mut self,
        session: SessionId,
        cx: &mut Context<Connection>,
    ) -> Task<()> {
        let saving = self.send_draft_edits(session.clone(), cx);
        cx.spawn(async move |this, cx| {
            if saving.await.is_err() {
                return;
            }
            this.update(cx, |connection, cx| {
                let checked = session.clone();
                let checking = connection.call(cx, move |takod| takod.check_summary(&checked));
                connection.take_the_answer(session, checking, cx);
            })
            .ok();
        })
    }

    pub fn stop_the_summary_check(&mut self, session: SessionId, cx: &mut Context<Connection>) {
        let stopped = session.clone();
        let stopping = self.call(cx, move |takod| takod.stop_summary_check(&stopped));
        self.take_the_answer(session, stopping, cx);
    }

    fn take_the_answer(
        &mut self,
        session: SessionId,
        answer: Task<Result<PullRequests, CallError>>,
        cx: &mut Context<Connection>,
    ) {
        let heard = self.flow_mut(&session).heard();
        let generation = self.generation;
        cx.spawn(async move |this, cx| {
            let answer = answer.await;
            this.update(cx, |connection, cx| {
                if connection.generation != generation {
                    return;
                }
                connection.note_whether_pushes_work(&answer);
                let flow = connection.flow_mut(&session);
                match answer {
                    Ok(state) => flow.take_answer(state, heard),
                    Err(error) => flow.fail(error.to_string()),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn open_pull_requests(
        &mut self,
        params: PullRequestOpenParams,
        cx: &mut Context<Connection>,
    ) -> Task<()> {
        let session = params.session.clone();
        let heard = self.flow_mut(&session).heard();
        let opening = self.call(cx, move |takod| takod.open_pull_requests(&params));
        let generation = self.generation;
        cx.spawn(async move |this, cx| {
            let opened = opening.await;
            this.update(cx, |connection, cx| {
                if connection.generation != generation {
                    return;
                }
                connection.note_whether_pushes_work(&opened);
                let flow = connection.flow_mut(&session);
                match opened {
                    Ok(state) => flow.opened(state, heard),
                    Err(error) => {
                        flow.refuse(&error);
                        connection.read_pull_requests(session, cx).detach();
                    }
                }
                cx.notify();
            })
            .ok();
        })
    }
}
