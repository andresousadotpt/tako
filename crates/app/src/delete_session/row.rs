use gpui::prelude::FluentBuilder;
use gpui::{App, Div, InteractiveElement, ParentElement, Styled, div, px};
use tako_protocol::types::SessionSummary;

use crate::parts::repo_badge::{BadgeSize, repo_badge};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const DELETING: &str = "Deleting…";
const DELETE_FAILED: &str = "Delete failed";
const FADED: f32 = 0.5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeleteState {
    Deleting,
    Failed,
}

pub fn add_missing<'a>(
    mut sessions: Vec<SessionSummary>,
    deleting: impl Iterator<Item = &'a (usize, SessionSummary)>,
) -> Vec<SessionSummary> {
    let mut missing: Vec<&(usize, SessionSummary)> = deleting
        .filter(|(_, summary)| sessions.iter().all(|one| one.session != summary.session))
        .collect();
    missing.sort_by_key(|(place, _)| *place);
    for (place, summary) in missing {
        sessions.insert((*place).min(sessions.len()), summary.clone());
    }
    sessions
}

pub fn state_line(summary: &SessionSummary, state: DeleteState, cx: &App) -> Div {
    let palette = cx.palette();
    let (name, text, color, badge_opacity) = match state {
        DeleteState::Deleting => ("deleting", DELETING, palette.muted, FADED),
        DeleteState::Failed => ("delete-failed", DELETE_FAILED, palette.error, 1.),
    };
    let selector = format!("{name}-{}", summary.session);
    let has_badges = summary.your_folders().next().is_some();
    let badges = summary.your_folders().map(|folder| {
        let folder = folder.display().to_string();
        div()
            .flex_none()
            .opacity(badge_opacity)
            .child(repo_badge(&folder, BadgeSize::Small, cx))
    });
    div()
        .debug_selector(move || selector)
        .flex()
        .items_center()
        .gap(px(3.))
        .overflow_hidden()
        .children(badges)
        .child(
            div()
                .flex_none()
                .when(has_badges, |text| text.ml(px(6.)))
                .text_role(TextRole::Detail, cx)
                .text_color(hsla(color))
                .child(text),
        )
}

#[cfg(test)]
mod tests {
    use tako_protocol::types::{SessionId, SessionState, SessionTitle};

    use super::*;

    fn summary(id: &str) -> SessionSummary {
        SessionSummary {
            session: SessionId(id.to_string()),
            title: SessionTitle::default(),
            folders: Vec::new(),
            scratch: None,
            state: SessionState::Done,
            waits_for: None,
            pull_requests_ended: None,
        }
    }

    fn names(sessions: &[SessionSummary]) -> Vec<&str> {
        sessions
            .iter()
            .map(|summary| summary.session.0.as_str())
            .collect()
    }

    #[test]
    fn a_session_takod_took_out_keeps_its_place() {
        let deleting = [(2, summary("c")), (0, summary("a"))];
        let listed = vec![summary("b"), summary("d")];
        let shown = add_missing(listed, deleting.iter());
        assert_eq!(names(&shown), ["a", "b", "c", "d"]);
    }

    #[test]
    fn a_listed_session_isnt_added_twice_and_a_short_list_works() {
        let deleting = [(0, summary("a")), (9, summary("b"))];
        let shown = add_missing(vec![summary("a")], deleting.iter());
        assert_eq!(names(&shown), ["a", "b"]);
    }
}
