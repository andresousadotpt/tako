use gpui::{
    AnyElement, App, Div, Entity, InteractiveElement, IntoElement, ParentElement, Stateful,
    StatefulInteractiveElement, Styled, div, px,
};
use tako_app::transcript::Entry;
use tako_protocol::agent::{Agent, AgentState};
use tako_protocol::arm::{ArmFailed, ArmId};
use tako_protocol::types::SessionId;

use crate::agent_catalog::card::install_button;
use crate::arm_ending::Details;
use crate::connection::Connection;
use crate::labels;
use crate::labels::{agent_catalog as catalog, getting_an_agent as text};
use crate::parts::button::{ButtonKind, button};
use crate::parts::error_line::error_box_with_buttons_at_the_left;
use crate::parts::progress_bar::progress_bar;
use crate::parts::working::working;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};
use crate::transcript_view::Rows;

const BAR_WIDTH: f32 = 300.;

pub fn getting_ready(rows: &Rows, agent: &str, cx: &App) -> AnyElement {
    let palette = cx.palette();
    let fetching = rows.connection.read(cx).fetch_of(agent);
    let title = text::getting_ready(&shown_agent(rows, agent, cx));
    div()
        .debug_selector(|| "getting-ready".to_string())
        .flex()
        .gap_2()
        .child(div().flex_none().pt(px(3.)).child(working(cx)))
        .child(
            div()
                .flex()
                .flex_col()
                .child(
                    div()
                        .text_role(TextRole::Button, cx)
                        .text_color(hsla(palette.text))
                        .child(title),
                )
                .child(
                    div()
                        .text_role(TextRole::Detail, cx)
                        .text_color(hsla(palette.muted))
                        .child(text::how_far(fetching)),
                )
                .child(
                    div()
                        .debug_selector(|| "fetch-progress".to_string())
                        .pt(px(7.))
                        .w(px(BAR_WIDTH))
                        .child(progress_bar(
                            text::share_done(fetching),
                            hsla(palette.border),
                            hsla(palette.tako_blue),
                        )),
                ),
        )
        .into_any_element()
}

pub fn failed(rows: &Rows, failure: &ArmFailed, details: Details, cx: &App) -> AnyElement {
    let agent = agent_of(rows, cx).unwrap_or_default();
    let listed = rows
        .view
        .upgrade()
        .and_then(|view| view.read(cx).listed_agent(&agent));
    if let Some(too_old) = listed.filter(|listed| listed.state == AgentState::TooOld) {
        let again = try_again_button(rows, cx);
        return too_old_card(&too_old, &rows.connection, again, cx).into_any_element();
    }
    let title = text::couldnt_get_ready(&shown_agent(rows, &agent, cx));
    let output = Some(failure.stderr.trim()).filter(|output| !output.is_empty());
    let shown_output = output.filter(|_| details.open).map(str::to_string);
    let body = div()
        .flex()
        .flex_col()
        .gap(px(2.))
        .child(div().text_role(TextRole::Button, cx).child(title))
        .child(text::why_and_whats_safe(&failure.message))
        .children(shown_output.map(|output| {
            div()
                .debug_selector(|| "fetch-details".to_string())
                .pt(px(4.))
                .text_role(TextRole::MonoSmall, cx)
                .child(output)
        }));
    let buttons = output
        .map(|_| details_button(rows, details, cx))
        .into_iter()
        .chain(another_agent_button(rows, &agent, cx))
        .chain([try_again_button(rows, cx)])
        .collect();
    div()
        .debug_selector(|| "agent-not-ready".to_string())
        .child(error_box_with_buttons_at_the_left(body, buttons, cx))
        .into_any_element()
}

pub fn too_old_card(
    agent: &Agent,
    connection: &Entity<Connection>,
    again: Stateful<Div>,
    cx: &App,
) -> Div {
    let palette = cx.palette();
    let reason = agent.reason.as_deref().unwrap_or_default();
    let get_a_copy = agent.copy_bytes.map(|bytes| {
        let label = catalog::get_takos_copy(Some(bytes));
        install_button(&agent.name, label, connection, cx)
    });
    div()
        .debug_selector(|| "agent-too-old".to_string())
        .flex()
        .flex_col()
        .w_full()
        .mt(px(8.))
        .px(px(14.))
        .py(px(12.))
        .rounded(px(10.))
        .border_1()
        .border_color(hsla(palette.border))
        .bg(hsla(palette.background))
        .child(
            div()
                .text_role(TextRole::Button, cx)
                .text_color(hsla(palette.soon))
                .child(catalog::too_old(&agent.shown_name)),
        )
        .child(
            div()
                .mt(px(3.))
                .text_role(TextRole::Detail, cx)
                .text_color(hsla(palette.text))
                .child(catalog::update_it_or_use_takos(reason)),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .mt(px(12.))
                .children(get_a_copy)
                .child(again),
        )
}

pub fn sign_in(rows: &Rows, cx: &App) -> Option<AnyElement> {
    let palette = cx.palette();
    let agent = agent_of(rows, cx)?;
    let listed = rows.view.upgrade()?.read(cx).listed_agent(&agent)?;
    if !listed.can_sign_in {
        return None;
    }
    let (view, arm) = (rows.view.clone(), rows.arm.clone());
    let open = button("sign-in", catalog::SIGN_IN, ButtonKind::Primary, cx)
        .debug_selector(|| "sign-in".to_string())
        .on_click(move |_, _, cx| {
            view.update(cx, |view, cx| {
                view.open_sign_in(agent.clone(), Some(arm.clone()), cx)
            })
            .ok();
        });
    let lines = text::THEN_YOUR_MESSAGE_GOES_OUT.map(|line| {
        div()
            .text_role(TextRole::Detail, cx)
            .text_color(hsla(palette.muted))
            .child(line)
    });
    let card = div()
        .debug_selector(|| "sign-in-to-an-agent".to_string())
        .flex()
        .items_center()
        .justify_between()
        .gap_4()
        .px(px(14.))
        .py(px(12.))
        .rounded(px(10.))
        .border_1()
        .border_color(hsla(palette.border))
        .bg(hsla(palette.background))
        .child(
            div()
                .flex()
                .flex_col()
                .min_w_0()
                .child(
                    div()
                        .text_role(TextRole::Button, cx)
                        .text_color(hsla(palette.text))
                        .child(text::sign_in_to(&listed.shown_name)),
                )
                .children(lines),
        )
        .child(open);
    Some(card.into_any_element())
}

fn agent_of(rows: &Rows, cx: &App) -> Option<String> {
    let live = rows.connection.read(cx).live_sessions();
    let info = live.session(&rows.session)?.arm_info(&rows.arm)?;
    Some(info.agent.clone())
}

fn shown_agent(rows: &Rows, agent: &str, cx: &App) -> String {
    rows.view.upgrade().map_or_else(
        || agent.to_string(),
        |view| view.read(cx).shown_agent(agent),
    )
}

fn details_button(rows: &Rows, details: Details, cx: &App) -> Stateful<Div> {
    let view = rows.view.clone();
    let label = if details.open {
        text::HIDE_DETAILS
    } else {
        text::SHOW_DETAILS
    };
    button("fetch-details-button", label, ButtonKind::Secondary, cx)
        .debug_selector(|| "show-details".to_string())
        .on_click(move |_, _, cx| {
            view.update(cx, |view, cx| view.toggle_entry(details.index, cx))
                .ok();
        })
}

fn another_agent_button(rows: &Rows, agent: &str, cx: &App) -> Option<Stateful<Div>> {
    let prompt = last_message(rows.connection.read(cx), &rows.session, &rows.arm)?;
    let view = rows.view.upgrade()?;
    let other = view.read(cx).another_ready_agent(agent)?;
    let (name, label) = (other.name.clone(), text::use_agent(&other.shown_name));
    let (view, session) = (rows.view.clone(), rows.session.clone());
    let button = button("use-another-agent", label, ButtonKind::Secondary, cx)
        .debug_selector(|| "use-another-agent".to_string())
        .on_click(move |_, window, cx| {
            let (session, prompt, name) = (session.clone(), prompt.clone(), name.clone());
            view.update(cx, |view, cx| {
                view.start_task(session, prompt, Some(name), window, cx)
            })
            .ok();
        });
    Some(button)
}

pub fn last_message(connection: &Connection, session: &SessionId, arm: &ArmId) -> Option<String> {
    let live = connection.live_sessions().session(session)?;
    let arm = live.arm(arm)?;
    let entries = arm.transcript().entries().iter().rev();
    entries.into_iter().find_map(|entry| match entry {
        Entry::You(message) => Some(message.clone()),
        _ => None,
    })
}

fn try_again_button(rows: &Rows, cx: &App) -> Stateful<Div> {
    let connection = rows.connection.clone();
    let arm = rows.arm.clone();
    button(
        "get-agent-again",
        labels::TRY_AGAIN,
        ButtonKind::Primary,
        cx,
    )
    .debug_selector(|| "try-again".to_string())
    .on_click(move |_, _, cx| {
        connection.update(cx, |connection, cx| {
            connection.start_arm_again(arm.clone(), cx)
        });
    })
}
