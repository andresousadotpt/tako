use gpui::{
    Context, Div, InteractiveElement, ParentElement, StatefulInteractiveElement, Styled, div, px,
};
use jiff::ZonedDateTime;
use tako_protocol::ask::{ErrorSource, ShownError};
use tako_protocol::schedule::{Schedule, ScheduleRun};
use tako_protocol::storage::FileError;
use tako_terminal::visible;

use super::{SchedulesPage, labels};
use crate::labels::{OPEN_FILE, TRY_AGAIN, in_your_time};
use crate::parts::error_line::{ASK_AN_AGENT, error_box_with_buttons_at_the_left};
use crate::pull_requests::draw::{main_button, other_button};
use crate::session_view::AskAnAgent;
use crate::settings_page::labels::place_and_reason;
use crate::theme::type_scale::{TextRole, TextRoleExt};

pub(super) fn about_a_run(
    schedule: &Schedule,
    run: &ScheduleRun,
    why: String,
    now: &ZonedDateTime,
) -> AskAnAgent {
    AskAnAgent {
        source: ErrorSource::Schedule {
            schedule: schedule.id.clone(),
            run: run.id.clone(),
        },
        shown: ShownError {
            message: why,
            output: String::new(),
            at: in_your_time(&run.started, now.time_zone()),
        },
        folder: None,
    }
}

impl SchedulesPage {
    pub(super) fn ask_error_about(&self, source: &ErrorSource) -> Option<String> {
        let (about, reason) = self.ask_error.as_ref()?;
        (about == source).then(|| reason.clone())
    }

    pub(super) fn cant_read_box(&self, error: &FileError, cx: &Context<SchedulesPage>) -> Div {
        let source = ErrorSource::File {
            path: error.path.clone(),
        };
        let name = error.path.file_name().unwrap_or_default().to_string_lossy();
        let title = labels::cant_read(&visible(&name));
        let why = place_and_reason(error.line, &visible(&error.message));
        let now = self.now();
        let ask = AskAnAgent {
            source: source.clone(),
            shown: ShownError {
                message: title.clone(),
                output: why.clone(),
                at: in_your_time(&now.timestamp().to_string(), now.time_zone()),
            },
            folder: None,
        };
        let text = div()
            .flex()
            .flex_col()
            .gap(px(3.))
            .child(div().text_role(TextRole::Button, cx).child(title))
            .child(why)
            .children(self.ask_error_about(&source));
        let path = error.path.clone();
        let ask = other_button("ask-about-the-file", ASK_AN_AGENT, cx)
            .on_click(cx.listener(move |_, _, _, cx| cx.emit(ask.clone())));
        let open = main_button("open-the-file", OPEN_FILE, cx)
            .on_click(move |_, _, cx| cx.open_with_system(&path));
        error_box_with_buttons_at_the_left(text, vec![ask, open], cx)
            .debug_selector(|| "cant-read-a-schedule".to_string())
    }

    pub(super) fn cant_list_box(&self, why: &str, cx: &Context<SchedulesPage>) -> Div {
        let text = div()
            .flex()
            .flex_col()
            .gap(px(3.))
            .child(
                div()
                    .text_role(TextRole::Button, cx)
                    .child(labels::CANT_LIST),
            )
            .child(why.to_string());
        let again = main_button("list-again", TRY_AGAIN, cx)
            .on_click(cx.listener(|page, _, _, cx| page.read(cx)));
        error_box_with_buttons_at_the_left(text, vec![again], cx)
            .debug_selector(|| "cant-list-schedules".to_string())
    }
}
