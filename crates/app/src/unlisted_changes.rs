pub mod output;

use std::env;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, Context, Div, Entity, InteractiveElement, IntoElement, ParentElement,
    Stateful, StatefulInteractiveElement, Styled, div, px,
};
use jiff::tz::TimeZone;
use tako_app::worktrees::{CantList, Listing, OlderChanges, WhyNot};
use tako_crash::hide_home;
use tako_protocol::ask::{ErrorSource, ShownError};
use tako_protocol::session::SessionInfo;
use tako_protocol::types::SessionId;

use self::output::{output_box, short_output};
use crate::delete_session::question::RepoFolders;
use crate::labels;
use crate::parts::button::{ButtonKind, button};
use crate::parts::empty_tab::{button_row, tab_text, title_and_text};
use crate::parts::error_band::{ErrorBand, TAB_INDENT, error_band};
use crate::parts::error_line::ASK_AN_AGENT;
use crate::session_view::AskAnAgent;
use crate::story_view::StoryView;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const TRY_AGAIN: &str = "changes-try-again";
const ASK: &str = "changes-ask-an-agent";
const ASK_ERROR: &str = "changes-ask-error";

struct Reason {
    text: String,
    output: String,
}

impl Reason {
    fn of(why: &WhyNot, info: Option<&SessionInfo>) -> Reason {
        let (text, output) = match why {
            WhyNot::GitFailed { repo, output } => {
                let folders = info.map(RepoFolders::of).unwrap_or_default();
                let name = repo.as_ref().map(|repo| folders.name(repo));
                (labels::git_failed_in(name.as_deref()), output.as_str())
            }
            WhyNot::NoAnswer => (labels::NO_ANSWER_IN_TIME.to_string(), ""),
            WhyNot::Other(text) => (hidden_home(text), ""),
        };
        Reason {
            text,
            output: hidden_home(output),
        }
    }
}

fn hidden_home(text: &str) -> String {
    hide_home(text, env::home_dir().as_deref())
}

pub fn ask_about(cant: &CantList, session: SessionId, info: Option<&SessionInfo>) -> AskAnAgent {
    let reason = Reason::of(&cant.why, info);
    let (message, output) = match cant.why {
        WhyNot::GitFailed { .. } | WhyNot::NoAnswer => (reason.text, reason.output),
        WhyNot::Other(_) => (labels::CHANGES_FAILED.to_string(), reason.text),
    };
    AskAnAgent {
        source: ErrorSource::Changes {
            session,
            repo: cant.why.repo().cloned(),
        },
        shown: ShownError {
            message,
            output,
            at: labels::in_your_time(&cant.at.to_string(), &TimeZone::system()),
        },
        folder: None,
    }
}

pub fn unlisted_changes(
    story: &Entity<StoryView>,
    info: Option<&SessionInfo>,
    cx: &App,
) -> Option<AnyElement> {
    let view = story.read(cx);
    match view.listing() {
        Some(Listing::Listed) => None,
        Some(Listing::TryingAgain) | None => Some(loading(cx)),
        Some(Listing::Failed(cant)) => {
            let reason = Reason::of(&cant.why, info);
            let ask_error = view.changes_ask_error().map(str::to_string);
            Some(failed(reason, ask_error, story, cx))
        }
    }
}

fn loading(cx: &App) -> AnyElement {
    tab_text()
        .debug_selector(|| "changes-loading".to_string())
        .text_role(TextRole::Body, cx)
        .text_color(hsla(cx.palette().muted))
        .child(labels::LOADING_DIFF)
        .into_any_element()
}

fn failed(
    reason: Reason,
    ask_error: Option<String>,
    story: &Entity<StoryView>,
    cx: &App,
) -> AnyElement {
    let is_long = output::is_long(&reason.output);
    let output = (!reason.output.is_empty()).then(|| {
        if is_long {
            output_box(reason.output, story.read(cx).output_scroll(), cx)
        } else {
            short_output(reason.output, cx)
        }
    });
    let ask_error = ask_error.map(|error| {
        div()
            .debug_selector(|| ASK_ERROR.to_string())
            .pt(px(9.))
            .text_role(TextRole::Detail, cx)
            .text_color(hsla(cx.palette().error))
            .child(error)
    });
    let buttons = [try_again(story, cx), ask(story, cx)];
    let buttons = button_row(buttons.map(IntoElement::into_any_element).into());
    tab_text()
        .id("changes-failed")
        .debug_selector(|| "changes-failed".to_string())
        .overflow_y_scroll()
        .children(title_and_text(labels::CHANGES_FAILED, reason.text, cx))
        .children(output)
        .child(buttons.when(is_long, |buttons| buttons.pt(px(18.))))
        .children(ask_error)
        .into_any_element()
}

pub fn older_changes_band(
    story: &Entity<StoryView>,
    info: Option<&SessionInfo>,
    cx: &App,
) -> Option<AnyElement> {
    let view = story.read(cx);
    let older = view.older_changes()?;
    let reason = older_reason(older, info, &TimeZone::system());
    let try_again = if older.is_loading {
        button(TRY_AGAIN, labels::LOADING_DIFF, ButtonKind::Waiting, cx)
            .debug_selector(|| "older-changes-loading".to_string())
    } else {
        try_again(story, cx)
    };
    let band = ErrorBand {
        title: labels::CHANGES_FAILED,
        text: reason.text.into(),
        text_role: TextRole::Detail,
        output: main_line(&reason.output).map(|line| line.to_string().into()),
        indent: TAB_INDENT,
        ask_error: view
            .changes_ask_error()
            .map(|error| error.to_string().into()),
    };
    let band = error_band(band, vec![try_again, ask(story, cx)], cx)
        .flex_none()
        .debug_selector(|| "older-changes".to_string());
    Some(band.into_any_element())
}

fn older_reason(older: &OlderChanges, info: Option<&SessionInfo>, zone: &TimeZone) -> Reason {
    let why = &older.cant.why;
    let reason = Reason::of(why, info);
    let names_a_repo = why.repo().is_some();
    let changes_from = labels::changes_from(&older.read_at, names_a_repo, zone);
    match why {
        WhyNot::GitFailed { .. } | WhyNot::NoAnswer => Reason {
            text: format!("{} {changes_from}", reason.text),
            output: reason.output,
        },
        WhyNot::Other(_) => Reason {
            text: changes_from,
            output: reason.text,
        },
    }
}

fn main_line(output: &str) -> Option<&str> {
    let mut lines = output.lines().filter(|line| !line.trim().is_empty());
    let first = lines.clone().next();
    lines.find(|line| line.starts_with("fatal:")).or(first)
}

fn try_again(story: &Entity<StoryView>, cx: &App) -> Stateful<Div> {
    button_for(
        TRY_AGAIN,
        labels::TRY_AGAIN,
        StoryView::list_again,
        story,
        cx,
    )
}

fn ask(story: &Entity<StoryView>, cx: &App) -> Stateful<Div> {
    button_for(
        ASK,
        ASK_AN_AGENT,
        StoryView::ask_about_the_changes,
        story,
        cx,
    )
}

type Action = fn(&mut StoryView, &mut Context<StoryView>);

fn button_for(
    id: &'static str,
    label: &'static str,
    action: Action,
    story: &Entity<StoryView>,
    cx: &App,
) -> Stateful<Div> {
    let story = story.clone();
    button(id, label, ButtonKind::Secondary, cx)
        .debug_selector(move || id.to_string())
        .on_click(move |_, _, cx| story.update(cx, action))
}

#[cfg(test)]
mod tests {
    use jiff::Timestamp;
    use tako_protocol::storage::RepoId;

    use super::*;

    fn older_text(why: WhyNot) -> String {
        let older = OlderChanges {
            cant: CantList {
                why,
                at: Timestamp::UNIX_EPOCH,
            },
            read_at: "2026-12-21T12:04:00Z".to_string(),
            is_loading: false,
        };
        older_reason(&older, None, &TimeZone::UTC).text
    }

    fn git_failed(repo: Option<&str>) -> WhyNot {
        WhyNot::GitFailed {
            repo: repo.map(|repo| RepoId(repo.to_string())),
            output: "fatal: unable to read tree".to_string(),
        }
    }

    #[test]
    fn older_changes_are_its_changes_only_after_a_repos_name() {
        assert_eq!(
            older_text(git_failed(Some("github.com/acme/sync-service"))),
            "git failed in sync-service. You see its changes from 12:04."
        );
        assert_eq!(
            older_text(git_failed(None)),
            "git failed. You see the changes from 12:04."
        );
        assert_eq!(
            older_text(WhyNot::NoAnswer),
            "takod didn't answer in time. You see the changes from 12:04."
        );
        assert_eq!(
            older_text(WhyNot::Other("The disk is full.".to_string())),
            "You see the changes from 12:04."
        );
    }

    #[test]
    fn the_main_line_is_gits_fatal_one() {
        let output = "error: bad object 8f3c1a2e\nfatal: unable to read tree\nhint: try gc";
        assert_eq!(main_line(output), Some("fatal: unable to read tree"));
        assert_eq!(
            main_line("\nThe disk is full.\nMore"),
            Some("The disk is full.")
        );
        assert_eq!(main_line(""), None);
    }
}
