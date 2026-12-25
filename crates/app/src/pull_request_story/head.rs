use gpui::{
    AnyElement, App, Context, Div, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, px,
};
use jiff::Timestamp;
use jiff::tz::TimeZone;
use tako_protocol::pull_request::link::PullRequestLink;
use tako_protocol::pull_request::story::ReadPullRequest;
use tako_terminal::visible;

use super::PullRequestStory;
use crate::labels::pull_request_story::{SHOW_THEM, has_new_commits, how_it_ended, place};
use crate::labels::push;
use crate::parts::button::text_button;
use crate::parts::repo_badge::{BadgeSize, repo_badge};
use crate::pull_requests::draw::blue_text;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const SPACE_BETWEEN_THE_LINES: f32 = 6.;
const BAND_HEIGHT: f32 = 40.;

pub fn head(
    link: &PullRequestLink,
    read: &ReadPullRequest,
    cx: &Context<PullRequestStory>,
) -> AnyElement {
    let band = (read.new_commits > 0).then(|| new_commits(read.new_commits, cx));
    div()
        .flex_none()
        .child(title_and_place(link, read, cx))
        .children(band)
        .into_any_element()
}

fn title_and_place(link: &PullRequestLink, read: &ReadPullRequest, cx: &App) -> Div {
    let palette = cx.palette();
    let badge = format!("{}/{}", link.host, link.project);
    let title = div()
        .flex_1()
        .min_w_0()
        .truncate()
        .text_role(TextRole::Label, cx)
        .text_color(hsla(palette.text))
        .child(visible(&read.title));
    let place = div()
        .debug_selector(|| "their-place".to_string())
        .flex_1()
        .min_w_0()
        .truncate()
        .text_role(TextRole::MonoSmall, cx)
        .font_weight(FontWeight::NORMAL)
        .text_color(hsla(palette.muted))
        .child(place(link, read));
    let line = || div().flex().items_center().gap_3();
    div()
        .debug_selector(|| "their-pull-request".to_string())
        .flex()
        .items_start()
        .gap_2()
        .px_4()
        .py(px(12.))
        .border_b_1()
        .border_color(hsla(palette.border))
        .child(repo_badge(&badge, BadgeSize::Medium, cx))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(SPACE_BETWEEN_THE_LINES))
                .child(line().child(title).child(state(read, cx)))
                .child(line().child(place).child(open_on_its_host(link, cx))),
        )
}

fn state(read: &ReadPullRequest, cx: &App) -> Div {
    let palette = cx.palette();
    let (text, color) = match &read.ended {
        None => (push::OPEN.to_string(), palette.success),
        Some(ended) => (
            how_it_ended(ended, Timestamp::now(), &TimeZone::system()),
            palette.muted,
        ),
    };
    div()
        .flex_none()
        .text_role(TextRole::Button, cx)
        .text_color(hsla(color))
        .child(text)
}

fn open_on_its_host(link: &PullRequestLink, cx: &App) -> impl IntoElement {
    let address = link.to_string();
    text_button(div().id("open-their-pull-request"), cx)
        .debug_selector(|| "open-their-pull-request".to_string())
        .flex_none()
        .text_role(TextRole::Detail, cx)
        .text_color(hsla(cx.palette().tako_blue_text))
        .child(push::open_on(link.host_type))
        .on_click(move |_, _, cx| cx.open_url(&address))
}

fn new_commits(count: u32, cx: &Context<PullRequestStory>) -> Div {
    let palette = cx.palette();
    let show_them = blue_text("show-new-commits", SHOW_THEM, cx)
        .on_click(cx.listener(|view, _, _, cx| view.show_new_commits(cx)));
    div()
        .debug_selector(|| "their-new-commits".to_string())
        .flex()
        .items_center()
        .h(px(BAND_HEIGHT))
        .px_4()
        .gap_3()
        .border_b_1()
        .border_color(hsla(palette.border))
        .bg(hsla(palette.ice))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_role(TextRole::Detail, cx)
                .text_color(hsla(palette.text))
                .child(has_new_commits(count)),
        )
        .child(show_them)
}
