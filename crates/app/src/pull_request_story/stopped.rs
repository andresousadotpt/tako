use gpui::{
    AnyElement, App, Context, Div, InteractiveElement, IntoElement, ParentElement, SharedString,
    Stateful, StatefulInteractiveElement, Styled, div, px,
};
use tako_protocol::git_host::HostNotReadyData;
use tako_protocol::pull_request::link::PullRequestLink;
use tako_terminal::{visible, visible_lines};

use super::PullRequestStory;
use crate::labels;
use crate::labels::pull_request_story::{
    CHOOSE_ITS_FOLDER, NEEDS_A_FOLDER, RUN_IT_THEN_TRY_AGAIN, cant_open, from_its_host, getting,
    where_is,
};
use crate::labels::push;
use crate::parts::button::{ButtonKind, button};
use crate::parts::empty_tab::{tab_title, text_under, title_and_text};
use crate::parts::error_line::ASK_AN_AGENT;
use crate::pull_requests::draw::sign_in_command;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};
use crate::unlisted_changes::output;

const ABOVE_THE_TITLE: f32 = 20.;
const ABOVE_THE_BUTTONS: f32 = 12.;
const ABOVE_THE_COMMAND: f32 = 10.;

pub enum Stopped {
    Loading,
    NeedsAFolder,
    SignedOut { title: String, command: String },
    CantOpen { why: Option<String>, output: String },
}

impl Stopped {
    pub fn signed_out(problem: &HostNotReadyData) -> Option<Stopped> {
        let cli = problem.host_type?.cli()?;
        Some(Stopped::SignedOut {
            title: push::isnt_signed_in(cli, problem.host.as_deref()?),
            command: problem.sign_in_command()?,
        })
    }
}

impl PullRequestStory {
    pub(super) fn render_stopped(
        &self,
        link: &PullRequestLink,
        stopped: Stopped,
        cx: &Context<PullRequestStory>,
    ) -> AnyElement {
        let page = page();
        let page = match stopped {
            Stopped::Loading => page
                .debug_selector(|| "getting-the-pull-request".to_string())
                .children(title_and_text(getting(link), from_its_host(link), cx)),
            Stopped::NeedsAFolder => page
                .debug_selector(|| "needs-its-folder".to_string())
                .children(title_and_text(where_is(link), NEEDS_A_FOLDER, cx))
                .child(buttons([self.choose_its_folder_button(cx)])),
            Stopped::SignedOut { title, command } => page
                .debug_selector(|| "cli-signed-out".to_string())
                .children(title_and_text(title, RUN_IT_THEN_TRY_AGAIN, cx))
                .child(
                    div()
                        .w_full()
                        .pt(px(ABOVE_THE_COMMAND))
                        .child(sign_in_command(0, command, cx)),
                )
                .child(buttons([self.try_again_button(cx)])),
            Stopped::CantOpen { why, output } => page
                .debug_selector(|| "cant-open-the-pull-request".to_string())
                .child(tab_title(cant_open(link), cx))
                .children(why.map(|why| text_under(visible(&why), cx)))
                .children(self.output(&output, cx))
                .child(buttons([
                    self.try_again_button(cx),
                    open_button(link, cx),
                    ask_button(output, cx),
                ])),
        };
        page.children(self.error.clone().map(|error| error_line(error, cx)))
            .into_any_element()
    }

    fn output(&self, output: &str, cx: &App) -> Option<AnyElement> {
        let shown = visible_lines(output.trim());
        if shown.is_empty() {
            None
        } else if output::is_long(&shown) {
            Some(output::output_box(shown, &self.output_scroll, cx))
        } else {
            Some(output::short_output(shown, cx))
        }
    }

    fn try_again_button(&self, cx: &Context<PullRequestStory>) -> Stateful<Div> {
        named("read-it-again", labels::TRY_AGAIN, ButtonKind::Primary, cx)
            .on_click(cx.listener(|view, _, _, cx| view.try_again(cx)))
    }

    fn choose_its_folder_button(&self, cx: &Context<PullRequestStory>) -> Stateful<Div> {
        named(
            "choose-its-folder",
            CHOOSE_ITS_FOLDER,
            ButtonKind::Primary,
            cx,
        )
        .on_click(cx.listener(|view, _, _, cx| view.choose_its_folder(cx)))
    }
}

fn page() -> Stateful<Div> {
    div()
        .id("pull-request-stopped")
        .flex()
        .flex_col()
        .flex_1()
        .min_h_0()
        .items_start()
        .overflow_y_scroll()
        .px_4()
        .pt(px(ABOVE_THE_TITLE))
}

fn buttons<const COUNT: usize>(buttons: [Stateful<Div>; COUNT]) -> Div {
    div()
        .flex()
        .flex_wrap()
        .gap_2()
        .pt(px(ABOVE_THE_BUTTONS))
        .children(buttons)
}

fn named(
    id: &'static str,
    label: impl Into<SharedString>,
    kind: ButtonKind,
    cx: &App,
) -> Stateful<Div> {
    button(id, label, kind, cx).debug_selector(move || id.to_string())
}

fn open_button(link: &PullRequestLink, cx: &App) -> Stateful<Div> {
    let address = link.to_string();
    let label = push::open_on(link.host_type);
    named("open-on-its-host", label, ButtonKind::Secondary, cx)
        .on_click(move |_, _, cx| cx.open_url(&address))
}

fn ask_button(output: String, cx: &Context<PullRequestStory>) -> Stateful<Div> {
    named("ask-about-it", ASK_AN_AGENT, ButtonKind::Secondary, cx)
        .on_click(cx.listener(move |view, _, _, cx| view.ask_an_agent(output.clone(), cx)))
}

fn error_line(error: String, cx: &App) -> Div {
    div()
        .debug_selector(|| "pull-request-call-error".to_string())
        .pt(px(9.))
        .text_role(TextRole::Detail, cx)
        .text_color(hsla(cx.palette().error))
        .child(error)
}
