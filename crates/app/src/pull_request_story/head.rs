use gpui::{
    AnyElement, App, Context, Div, FontWeight, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, px,
};
use jiff::Timestamp;
use jiff::tz::TimeZone;
use tako_protocol::pull_request::link::PullRequestLink;
use tako_protocol::pull_request::story::ReadPullRequest;
use tako_terminal::{visible, visible_lines};

use super::PullRequestStory;
use crate::labels::TRY_AGAIN;
use crate::labels::pull_request_story::{
    ITS_COMMITS_CHANGED, SHOW_THE_NEW_VERSION, SHOW_THEM, cant_get_the_news, has_new_commits,
    how_it_ended, place,
};
use crate::labels::push;
use crate::parts::button::text_button;
use crate::parts::error_line::{ASK_AN_AGENT, error_box};
use crate::parts::repo_badge::{BadgeSize, repo_badge};
use crate::pull_requests::draw::{blue_text, main_button, other_button};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const SPACE_BETWEEN_THE_LINES: f32 = 6.;
const BAND_HEIGHT: f32 = 40.;
const ERROR_LINE_HEIGHT: f32 = 19.;
const HIGHEST_ERROR: f32 = 130.;

impl PullRequestStory {
    pub(super) fn render_head(
        &self,
        link: &PullRequestLink,
        read: &ReadPullRequest,
        cx: &Context<PullRequestStory>,
    ) -> AnyElement {
        let not_shown = self.no_news.as_ref().filter(|no_news| no_news.of == *read);
        let news = if read.has_news() {
            Some(match not_shown {
                Some(no_news) => self.no_news(read, &no_news.why, cx),
                None => news(read, cx),
            })
        } else {
            let why = read.fetch_failed.as_ref();
            why.map(|why| self.no_news(read, why, cx))
        };
        div()
            .flex_none()
            .child(title_and_place(link, read, cx))
            .children(news)
            .into_any_element()
    }

    fn no_news(&self, read: &ReadPullRequest, why: &str, cx: &Context<PullRequestStory>) -> Div {
        let output = why.to_string();
        let again = main_button("try-the-news-again", TRY_AGAIN, cx)
            .on_click(cx.listener(|view, _, _, cx| view.try_the_news_again(cx)));
        let ask = other_button("ask-about-the-news", ASK_AN_AGENT, cx)
            .on_click(cx.listener(move |view, _, _, cx| view.ask_an_agent(output.clone(), cx)));
        let ask_error = self.error.clone().map(|error| {
            div()
                .debug_selector(|| "news-ask-error".to_string())
                .child(error)
        });
        let text = div()
            .id("why-no-news")
            .max_h(px(HIGHEST_ERROR))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .line_height(px(ERROR_LINE_HEIGHT))
            .child(cant_get_the_news(read))
            .child(visible_lines(why.trim()))
            .children(ask_error);
        div()
            .debug_selector(|| "no-news".to_string())
            .px_4()
            .py(px(10.))
            .border_b_1()
            .border_color(hsla(cx.palette().border))
            .child(error_box(div().child(text), vec![again, ask], cx))
    }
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
    text_button(
        div().id("open-their-pull-request"),
        push::open_on(link.host_type),
        cx,
    )
    .debug_selector(|| "open-their-pull-request".to_string())
    .flex_none()
    .text_role(TextRole::Detail, cx)
    .text_color(hsla(cx.palette().tako_blue_text))
    .child(push::open_on(link.host_type))
    .on_click(move |_, _, cx| cx.open_url(&address))
}

fn news(read: &ReadPullRequest, cx: &Context<PullRequestStory>) -> Div {
    let palette = cx.palette();
    let (text, show) = match read.new_commits {
        0 => (ITS_COMMITS_CHANGED.to_string(), SHOW_THE_NEW_VERSION),
        count => (has_new_commits(count), SHOW_THEM),
    };
    let show = blue_text("show-new-commits", show, cx)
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
                .child(text),
        )
        .child(show)
}
