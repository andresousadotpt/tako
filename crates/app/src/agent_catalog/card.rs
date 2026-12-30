use gpui::{
    AnyElement, App, Div, Entity, InteractiveElement, IntoElement, ParentElement, SharedString,
    Stateful, StatefulInteractiveElement, Styled, div, px,
};
use gpui_component::Icon;
use gpui_kit_assets::IconName;
use tako_protocol::agent_catalog::{CatalogAgent, CatalogState};

use crate::connection::Connection;
use crate::labels::agent_catalog as labels;
use crate::labels::getting_an_agent::share_done;
use crate::parts::button::{ButtonKind, button};
use crate::parts::progress_bar::progress_bar;
use crate::theme::palette::Color;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const HEIGHT: f32 = 62.;
const BESIDE_THE_EDGE: f32 = 14.;
const CHECK: f32 = 12.;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Network {
    Online,
    Offline,
}

pub fn card(
    agent: &CatalogAgent,
    network: Network,
    connection: &Entity<Connection>,
    cx: &App,
) -> Stateful<Div> {
    let palette = cx.palette();
    let fetching = connection.read(cx).fetch_of(&agent.name);
    let is_installing = agent.state == CatalogState::Installing;
    let detail = if is_installing {
        labels::how_far(fetching)
    } else {
        labels::what_the_card_says(agent)
    };
    let color = if agent.state == CatalogState::Failed {
        palette.error
    } else {
        palette.muted
    };
    let id = SharedString::from(format!("catalog-{}", agent.name));
    let selector = id.to_string();
    div()
        .id(id)
        .debug_selector(move || selector)
        .relative()
        .flex()
        .items_center()
        .justify_between()
        .gap_3()
        .min_h(px(HEIGHT))
        .px(px(BESIDE_THE_EDGE))
        .py(px(10.))
        .rounded(px(9.))
        .border_1()
        .border_color(hsla(palette.border))
        .bg(hsla(palette.background))
        .child(name_and_detail(&agent.shown_name, detail, color, cx))
        .children(what_you_can_do(agent, network, connection, cx))
        .children(is_installing.then(|| bar_at_the_bottom(share_done(fetching), 8., cx)))
}

pub fn name_and_detail(name: &str, detail: String, color: Color, cx: &App) -> Div {
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .gap(px(2.))
        .child(
            div()
                .truncate()
                .text_role(TextRole::Button, cx)
                .text_color(hsla(cx.palette().text))
                .child(name.to_string()),
        )
        .child(
            div()
                .text_role(TextRole::Detail, cx)
                .text_color(hsla(color))
                .child(detail),
        )
}

pub fn bar_at_the_bottom(share: f32, bottom: f32, cx: &App) -> Div {
    let palette = cx.palette();
    div()
        .debug_selector(|| "install-progress".to_string())
        .absolute()
        .left(px(BESIDE_THE_EDGE))
        .right(px(BESIDE_THE_EDGE))
        .bottom(px(bottom))
        .child(progress_bar(
            share,
            hsla(palette.border),
            hsla(palette.tako_blue),
        ))
}

fn what_you_can_do(
    agent: &CatalogAgent,
    network: Network,
    connection: &Entity<Connection>,
    cx: &App,
) -> Option<AnyElement> {
    let name = agent.name.as_str();
    match agent.state {
        CatalogState::Yours | CatalogState::Installed => Some(on_your_mac(cx).into_any_element()),
        CatalogState::CanInstall if network == Network::Offline => {
            let install = button_for(name, "install", labels::INSTALL, ButtonKind::Disabled, cx);
            Some(install.into_any_element())
        }
        CatalogState::CanInstall => {
            Some(install_button(name, labels::INSTALL, connection, cx).into_any_element())
        }
        CatalogState::Failed => {
            Some(install_button(name, labels::TRY_AGAIN, connection, cx).into_any_element())
        }
        CatalogState::Installing => Some(cancel_button(name, connection, cx).into_any_element()),
        CatalogState::CantInstall => {
            let page = agent.page.clone()?;
            let open = button_for(name, "page", labels::ITS_PAGE, ButtonKind::Secondary, cx)
                .on_click(move |_, _, cx| cx.open_url(&page));
            Some(open.into_any_element())
        }
    }
}

pub fn button_for(
    agent: &str,
    what: &str,
    label: impl Into<SharedString>,
    kind: ButtonKind,
    cx: &App,
) -> Stateful<Div> {
    let id = format!("{what}-{agent}");
    let selector = id.clone();
    button(SharedString::from(id), label, kind, cx).debug_selector(move || selector)
}

pub fn install_button(
    agent: &str,
    label: impl Into<SharedString>,
    connection: &Entity<Connection>,
    cx: &App,
) -> Stateful<Div> {
    let (connection, name) = (connection.clone(), agent.to_string());
    button_for(agent, "install", label, ButtonKind::Secondary, cx).on_click(move |_, _, cx| {
        connection.update(cx, |connection, cx| {
            connection.install_agent(name.clone(), cx)
        });
    })
}

pub fn cancel_button(agent: &str, connection: &Entity<Connection>, cx: &App) -> Stateful<Div> {
    let (connection, name) = (connection.clone(), agent.to_string());
    button_for(agent, "cancel", labels::CANCEL, ButtonKind::Secondary, cx).on_click(
        move |_, _, cx| {
            connection.update(cx, |connection, cx| {
                connection.stop_installing(name.clone(), cx)
            });
        },
    )
}

fn on_your_mac(cx: &App) -> Div {
    let success = hsla(cx.palette().success);
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(6.))
        .text_role(TextRole::Detail, cx)
        .text_color(success)
        .child(
            Icon::new(IconName::Check)
                .size(px(CHECK))
                .text_color(success),
        )
        .child(labels::ON_YOUR_MAC)
}
