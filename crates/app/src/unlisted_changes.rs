use std::env;

use gpui::{
    AnyElement, App, Context, Entity, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, px,
};
use jiff::tz::TimeZone;
use tako_app::worktrees::{CantList, Listing, WhyNot};
use tako_crash::hide_home;
use tako_protocol::ask::{ErrorSource, ShownError};
use tako_protocol::session::SessionInfo;
use tako_protocol::types::SessionId;

use crate::delete_session::question::RepoFolders;
use crate::labels;
use crate::parts::button::{ButtonKind, button};
use crate::parts::empty_tab::{button_row, tab_text, title_and_text};
use crate::parts::error_line::ASK_AN_AGENT;
use crate::session_view::AskAnAgent;
use crate::story_view::StoryView;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const TRY_AGAIN: &str = "changes-try-again";
const ASK: &str = "changes-ask-an-agent";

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
    let palette = cx.palette();
    let output = (!reason.output.is_empty()).then(|| {
        div()
            .w_full()
            .pt(px(8.))
            .text_role(TextRole::MonoSmall, cx)
            .text_color(hsla(palette.muted))
            .child(reason.output)
    });
    let ask_error = ask_error.map(|error| {
        div()
            .debug_selector(|| "changes-ask-error".to_string())
            .pt(px(9.))
            .text_role(TextRole::Detail, cx)
            .text_color(hsla(palette.error))
            .child(error)
    });
    let buttons = vec![
        button_for(
            TRY_AGAIN,
            labels::TRY_AGAIN,
            StoryView::list_again,
            story,
            cx,
        ),
        button_for(
            ASK,
            ASK_AN_AGENT,
            StoryView::ask_about_the_changes,
            story,
            cx,
        ),
    ];
    tab_text()
        .id("changes-failed")
        .debug_selector(|| "changes-failed".to_string())
        .overflow_y_scroll()
        .children(title_and_text(labels::CHANGES_FAILED, reason.text, cx))
        .children(output)
        .child(button_row(buttons))
        .children(ask_error)
        .into_any_element()
}

type Action = fn(&mut StoryView, &mut Context<StoryView>);

fn button_for(
    id: &'static str,
    label: &'static str,
    action: Action,
    story: &Entity<StoryView>,
    cx: &App,
) -> AnyElement {
    let story = story.clone();
    button(id, label, ButtonKind::Secondary, cx)
        .debug_selector(move || id.to_string())
        .on_click(move |_, _, cx| story.update(cx, action))
        .into_any_element()
}
