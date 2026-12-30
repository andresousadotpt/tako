use gpui::{
    Context, Div, InteractiveElement, ParentElement, StatefulInteractiveElement, Styled, div,
};
use jiff::Timestamp;
use jiff::tz::TimeZone;
use tako_protocol::ask::{ErrorSource, ShownError};
use tako_protocol::storage::FileError;
use tako_terminal::visible;

use super::panel::shown_path;
use super::{ReposPage, labels};
use crate::labels::in_your_time;
use crate::parts::button::{ButtonKind, button};
use crate::parts::error_line::{ASK_AN_AGENT, error_box_with_buttons_at_the_left};
use crate::session_view::AskAnAgent;
use crate::settings_page::labels::{OPEN_FILE, place_and_reason};
use crate::theme::type_scale::{TextRole, TextRoleExt};

pub(super) struct Trouble {
    source: ErrorSource,
    title: String,
    why: String,
}

impl Trouble {
    pub fn cant_read(error: &FileError) -> Trouble {
        let name = error.path.file_name().unwrap_or_default();
        Trouble {
            source: ErrorSource::File {
                path: error.path.clone(),
            },
            title: labels::cant_read(&visible(&name.to_string_lossy())),
            why: place_and_reason(error.line, &visible(&error.message)),
        }
    }

    pub fn cant_list(why: &str) -> Trouble {
        Trouble {
            source: ErrorSource::RepoSettings,
            title: labels::CANT_LIST.to_string(),
            why: why.to_string(),
        }
    }

    pub fn with_its_folder(mut self) -> Trouble {
        if let ErrorSource::File { path } = &self.source
            && let Some(folder) = path.parent()
        {
            self.why = labels::why_and_where(&self.why, &shown_path(folder));
        }
        self
    }

    pub fn rows_cant_change(mut self) -> Trouble {
        self.why = labels::why_the_rows_cant_change(&self.why);
        self
    }

    fn ask(&self) -> AskAnAgent {
        AskAnAgent {
            source: self.source.clone(),
            shown: ShownError {
                message: self.title.clone(),
                output: self.why.clone(),
                at: in_your_time(&Timestamp::now().to_string(), &TimeZone::system()),
            },
            folder: None,
        }
    }
}

impl ReposPage {
    pub(super) fn trouble_box(&self, trouble: Trouble, cx: &Context<ReposPage>) -> Div {
        let about = self.ask_error.as_ref();
        let ask_error = about
            .filter(|(source, _)| *source == trouble.source)
            .map(|(_, reason)| reason.clone());
        let text = div()
            .flex()
            .flex_col()
            .child(
                div()
                    .text_role(TextRole::Button, cx)
                    .child(trouble.title.clone()),
            )
            .child(trouble.why.clone())
            .children(ask_error);
        let kind = trouble.source.kind();
        let way_out = match &trouble.source {
            ErrorSource::File { path } => {
                let path = path.clone();
                button("open-the-file", OPEN_FILE, ButtonKind::Primary, cx)
                    .debug_selector(|| "open-the-file".to_string())
                    .on_click(move |_, _, cx| cx.open_with_system(&path))
            }
            _ => button("list-again", labels::TRY_AGAIN, ButtonKind::Primary, cx)
                .debug_selector(|| "list-again".to_string())
                .on_click(cx.listener(|page, _, _, cx| page.read_again(cx))),
        };
        let ask = button("ask-about-repos", ASK_AN_AGENT, ButtonKind::Secondary, cx)
            .debug_selector(move || format!("ask-about-{kind}"))
            .on_click(cx.listener(move |_, _, _, cx| cx.emit(trouble.ask())));
        error_box_with_buttons_at_the_left(text, vec![ask, way_out], cx)
    }
}
