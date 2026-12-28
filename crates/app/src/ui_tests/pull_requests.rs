use std::path::PathBuf;

use gpui::{TestAppContext, VisualTestContext, px, size};
use serde_json::{Value, json};
use tako_protocol::pull_request::PullRequests;
use tako_protocol::{RpcError, method};

use super::Harness;
use crate::previews::pull_requests::states::*;
use crate::previews::right_pane::sample_worktree_folder;
use crate::pull_requests::card::{Act, Block, Card, RepoMark, RepoState, Review, Told};
use crate::session_status::{self, StatusLine, Tone};
use crate::shell;

mod after_merge;
mod approval;
mod cards;
mod changes;
mod check;
mod ended;
mod hosts;
mod left_out;
mod order;
#[cfg(debug_assertions)]
mod real_push;
mod summary;
mod tab;

fn open(state: PullRequests, cx: &mut TestAppContext) -> Harness {
    let takod = three_repos();
    takod.set_pull_requests(state);
    let harness = Harness::start_with(cx, takod, true);
    let window = harness.window(cx).into();
    VisualTestContext::from_window(window, cx).simulate_resize(size(px(1_440.), px(900.)));
    harness.click("session-retry", cx);
    harness
}

pub fn open_with_prs(cx: &mut TestAppContext) -> Harness {
    open(sample(), cx)
}

fn review(state: PullRequests, cx: &mut TestAppContext) -> Harness {
    let harness = open(state, cx);
    harness.click("open-prs", cx);
    harness
}

fn hear(harness: &Harness, state: &PullRequests, cx: &mut TestAppContext) {
    harness.takod.set_pull_requests(state.clone());
    let changed = serde_json::to_value(state).unwrap();
    harness
        .takod
        .notify_app(method::PULL_REQUEST_CHANGED, Some(changed));
    cx.run_until_parked();
}

fn refused(error: RpcError, cx: &mut TestAppContext) -> Harness {
    let harness = review(sample(), cx);
    harness.takod.fail_with(method::PULL_REQUEST_OPEN, error);
    harness.click("push-and-open", cx);
    harness
}

fn card(harness: &Harness, cx: &mut TestAppContext) -> Option<Card> {
    harness
        .window(cx)
        .read_with(cx, |workspace, cx| {
            let view = workspace.session_view().read(cx);
            view.review_card().read(cx).card(cx)
        })
        .unwrap()
}

fn told(harness: &Harness, cx: &mut TestAppContext) -> Told {
    match card(harness, cx) {
        Some(Card::Told(told)) => told,
        other => panic!("{other:?} shows"),
    }
}

fn in_the_sidebar(cx: &mut TestAppContext) -> Option<StatusLine> {
    cx.update(|cx| {
        let connection = shell::connection(cx).read(cx);
        session_status::lines(connection, cx).remove(&session())
    })
}

fn trouble(harness: &Harness, cx: &mut TestAppContext) -> Option<String> {
    harness
        .window(cx)
        .read_with(cx, |workspace, cx| {
            workspace.session_view().read(cx).push_trouble(cx)
        })
        .unwrap()
}

fn type_text(harness: &Harness, text: &str, cx: &mut TestAppContext) {
    let window = harness.window(cx);
    cx.simulate_input(window.into(), text);
    cx.run_until_parked();
}

fn review_changes(state: PullRequests, cx: &mut TestAppContext) -> Harness {
    let harness = open(state, cx);
    harness.click("push-changes", cx);
    harness
}

fn reviewed(harness: &Harness, cx: &mut TestAppContext) -> Review {
    match card(harness, cx) {
        Some(Card::Review(review)) => review,
        other => panic!("{other:?} shows"),
    }
}

fn assert_in_the_sidebar(tone: Tone, text: &str, cx: &mut TestAppContext) {
    let expected = StatusLine {
        tone,
        text: text.to_string(),
    };
    assert_eq!(in_the_sidebar(cx), Some(expected));
}

fn rows_of(told: &Told) -> Vec<(RepoMark, RepoState)> {
    let rows = told.blocks.iter().find_map(|block| match block {
        Block::Repos(rows) => Some(rows),
        _ => None,
    });
    let rows = rows.expect("the card shows repos").iter();
    rows.map(|row| (row.mark, row.state.clone())).collect()
}

fn said(text: &str) -> RepoState {
    RepoState::Said(text.to_string())
}

fn labels(told: &Told) -> Vec<String> {
    told.buttons.iter().map(Act::label).collect()
}

fn opens(harness: &Harness) -> Vec<Value> {
    harness.takod.sent(method::PULL_REQUEST_OPEN)
}

fn edits(harness: &Harness) -> Vec<Value> {
    let sent = harness.takod.sent(method::PULL_REQUEST_EDIT);
    sent.into_iter()
        .map(|sent| sent["change"].clone())
        .collect()
}

fn worktree(repo: &str) -> PathBuf {
    sample_worktree_folder(repo)
}

fn included(repo: &str, included: bool) -> Value {
    json!({"kind": "include", "worktree": worktree(repo), "included": included})
}
