use std::env;

use gpui::{
    App, Context, Div, Entity, InteractiveElement, IntoElement, ParentElement, Render, Stateful,
    StatefulInteractiveElement, Styled, Subscription, Window, div, px,
};
use gpui_component::{Icon, IconName};
use tako_protocol::types::SessionId;

use super::after_merge::{AfterMerge, AskedPart, AskedWorktree, KeptWorktree, LeftWorktree};
use super::draw::{buttons, main_button, other_button};
use crate::connection::Connection;
use crate::delete_session::question_body::listed;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const KEEP_WORKTREE: &str = "Keep worktree";

pub struct AfterMergeView {
    connection: Entity<Connection>,
    session: Option<SessionId>,
    _subscription: Subscription,
}

impl AfterMergeView {
    pub fn new(connection: Entity<Connection>, cx: &mut Context<AfterMergeView>) -> AfterMergeView {
        AfterMergeView {
            _subscription: cx.observe(&connection, |_, _, cx| cx.notify()),
            connection,
            session: None,
        }
    }

    pub fn show(&mut self, session: Option<SessionId>, cx: &mut Context<AfterMergeView>) {
        self.session = session;
        cx.notify();
    }

    pub fn shown(&self, cx: &App) -> AfterMerge {
        let connection = self.connection.read(cx);
        let shown = self.session.as_ref().and_then(|session| {
            let flow = connection.push_flow(session)?;
            let live = connection.live_sessions().session(session)?;
            Some(AfterMerge::of(
                flow,
                live.info(),
                env::home_dir().as_deref(),
            ))
        });
        shown.unwrap_or_default()
    }

    fn asks(&self, place: usize, asked: AskedWorktree, cx: &Context<AfterMergeView>) -> Div {
        let discard = asked.discard.clone();
        let worktree = discard.worktree.clone();
        let keep = main_button("keep-worktree", KEEP_WORKTREE, cx).on_click(cx.listener(
            move |view, _, _, cx| {
                let worktree = worktree.clone();
                view.with_the_session(cx, |connection, session, cx| {
                    connection.keep_a_worktree(session, worktree, cx);
                });
            },
        ));
        let delete = other_button("delete-worktree", asked.confirm, cx)
            .text_color(hsla(cx.palette().error))
            .on_click(cx.listener(move |view, _, _, cx| {
                let discard = discard.clone();
                view.with_the_session(cx, |connection, session, cx| {
                    connection.delete_a_worktree(session, discard, cx);
                });
            }));
        let parts = asked.parts.iter().map(|part| asked_part(part, cx));
        card(cx)
            .child(title(place, asked.title, cx))
            .children(parts)
            .child(buttons().child(keep).child(delete))
    }

    fn with_the_session(
        &self,
        cx: &mut Context<AfterMergeView>,
        act: impl FnOnce(&mut Connection, SessionId, &mut Context<Connection>),
    ) {
        if let Some(session) = self.session.clone() {
            self.connection
                .update(cx, |connection, cx| act(connection, session, cx));
        }
    }
}

impl Render for AfterMergeView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<AfterMergeView>) -> impl IntoElement {
        let shown = self.shown(cx);
        let left = shown.left.into_iter().enumerate();
        let cards: Vec<Div> = left
            .map(|(place, left)| match left {
                LeftWorktree::Kept(kept) => kept_card(place, kept, cx),
                LeftWorktree::Asks(asked) => self.asks(place, asked, cx),
            })
            .collect();
        div()
            .debug_selector(|| "after-merge".to_string())
            .flex()
            .flex_col()
            .gap(px(14.))
            .children(shown.merged.map(|line| merged_line(line, cx)))
            .children(cards)
    }
}

fn merged_line(line: String, cx: &App) -> Div {
    let palette = cx.palette();
    div()
        .debug_selector(|| "all-merged".to_string())
        .flex()
        .items_center()
        .gap(px(9.))
        .text_role(TextRole::Body, cx)
        .text_color(hsla(palette.text))
        .child(
            Icon::new(IconName::Check)
                .size(px(12.))
                .text_color(hsla(palette.success)),
        )
        .child(line)
}

fn card(cx: &App) -> Div {
    let palette = cx.palette();
    div()
        .flex()
        .flex_col()
        .gap(px(9.))
        .p(px(14.))
        .rounded(px(8.))
        .border_1()
        .border_color(hsla(palette.border))
        .bg(hsla(palette.subtle))
}

fn title(place: usize, text: String, cx: &App) -> Stateful<Div> {
    div()
        .id(("left-worktree", place))
        .text_role(TextRole::Label, cx)
        .text_color(hsla(cx.palette().text))
        .child(text)
}

fn why(text: String, cx: &App) -> Div {
    div()
        .text_role(TextRole::Detail, cx)
        .line_height(px(18.))
        .text_color(hsla(cx.palette().muted))
        .child(text)
}

fn kept_card(place: usize, kept: KeptWorktree, cx: &App) -> Div {
    card(cx)
        .child(title(place, kept.title, cx))
        .child(why(kept.why, cx))
        .child(
            div()
                .truncate()
                .text_role(TextRole::MonoSmall, cx)
                .text_color(hsla(cx.palette().muted))
                .child(kept.path),
        )
}

fn asked_part(part: &AskedPart, cx: &App) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(9.))
        .child(why(part.why.clone(), cx))
        .child(listed(&part.rows, cx))
}
