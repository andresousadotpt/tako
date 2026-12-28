use gpui::{
    AnyElement, App, Context, Div, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, px,
};
use tako_protocol::agent::AgentState;
use tako_protocol::storage::FileVaultState;

use crate::parts::button::{ButtonKind, button};
use crate::settings_page::labels::privacy as labels;
use crate::settings_page::parts::{Note, RowLook, detail_text, drawing_row, quiet_text, row};
use crate::settings_page::pictures::{flow, secrets, sizes_bar};
use crate::settings_page::{SettingsPage, reset};
use crate::tako_home;
use crate::theme::palette::Color;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const FILEVAULT_SETTINGS: &str =
    "x-apple.systempreferences:com.apple.preference.security?FileVault";

impl SettingsPage {
    pub(super) fn tako_home_row(&self, look: RowLook, cx: &Context<SettingsPage>) -> AnyElement {
        let palette = cx.palette();
        let sizes = self.your_mac.sizes.as_ref();
        let total = sizes.map_or_else(
            || labels::COUNTING.to_string(),
            |sizes| labels::size(sizes.total()),
        );
        let show = button(
            "show-tako-home",
            labels::SHOW_IN_FINDER,
            ButtonKind::Secondary,
            cx,
        )
        .debug_selector(|| "show-tako-home".to_string())
        .on_click(|_, _, cx| tako_home::show_in_finder(cx));
        let title = div()
            .text_role(TextRole::Mono, cx)
            .text_color(hsla(palette.text))
            .child(look.title);
        let heading = div()
            .flex()
            .items_center()
            .gap_3()
            .child(title)
            .child(quiet_text(total, cx).flex_1())
            .child(show);
        let id = look.id;
        div()
            .debug_selector(move || id.to_string())
            .flex()
            .flex_col()
            .px(px(16.))
            .pt(px(10.))
            .pb(px(16.))
            .child(heading)
            .child(sizes_bar::bar(sizes, cx).mt(px(13.)))
            .child(sizes_bar::legend(sizes, cx).mt(px(9.)))
            .into_any_element()
    }

    pub(super) fn indexes_row(&self, look: RowLook, cx: &Context<SettingsPage>) -> AnyElement {
        if self.your_mac.is_rebuilding() {
            let look = with_detail(look, labels::SEARCH_STILL_WORKS, cx);
            let runs = colored(labels::REBUILDING, cx.palette().tako_blue_text, cx)
                .debug_selector(|| "rebuilding-indexes".to_string());
            return row(look, runs, cx);
        }
        let look = RowLook {
            note: self
                .your_mac
                .rebuild_error
                .as_ref()
                .map(|reason| Note::Failure(labels::not_rebuilt(reason))),
            ..look
        };
        let rebuild = |kind| {
            button("rebuild-indexes", labels::REBUILD, kind, cx)
                .debug_selector(|| "rebuild-indexes".to_string())
        };
        let rebuild = if self.is_linked(cx) {
            rebuild(ButtonKind::Secondary)
                .on_click(cx.listener(|page, _, _, cx| page.rebuild_the_indexes(cx)))
        } else {
            rebuild(ButtonKind::Disabled)
        };
        row(look, rebuild, cx)
    }

    pub(super) fn disk_encryption_row(
        &self,
        look: RowLook,
        cx: &Context<SettingsPage>,
    ) -> AnyElement {
        match self.your_mac.filevault {
            Some(FileVaultState::On) => {
                let on = colored(labels::FILEVAULT_IS_ON, cx.palette().success, cx)
                    .debug_selector(|| "filevault-is-on".to_string());
                row(look, on, cx)
            }
            Some(FileVaultState::Off) => {
                let open = button(
                    "open-filevault-settings",
                    labels::OPEN_SYSTEM_SETTINGS,
                    ButtonKind::Secondary,
                    cx,
                )
                .debug_selector(|| "open-filevault-settings".to_string())
                .on_click(|_, _, cx| cx.open_url(FILEVAULT_SETTINGS));
                let look = RowLook {
                    note: Some(Note::Problem(labels::TAKO_ENCRYPTS_NOTHING.to_string())),
                    ..with_detail(look, labels::FILEVAULT_IS_OFF, cx)
                };
                row(look, open, cx)
            }
            Some(FileVaultState::Unknown) => row(look, quiet_text(labels::TAKO_CANT_TELL, cx), cx),
            None => row(look, div(), cx),
        }
    }

    pub(super) fn your_agents_row(&self, look: RowLook, cx: &Context<SettingsPage>) -> AnyElement {
        let agents = self.connection.read(cx).agents();
        let names: Vec<String> = agents
            .iter()
            .filter(|agent| agent.state != AgentState::NotInstalled)
            .map(|agent| agent.shown_name.clone())
            .collect();
        let found_none = !agents.is_empty() && names.is_empty();
        let drawing = flow::draw(names, cx)
            .children(found_none.then(|| flow::beside_the_edge(labels::NO_AGENT, cx)));
        drawing_row(look, drawing, cx)
    }

    pub(super) fn learner_model_row(
        &self,
        look: RowLook,
        cx: &Context<SettingsPage>,
    ) -> AnyElement {
        reset::row::draw(&self.reset, look, cx)
    }

    pub(super) fn remove_secrets_row(
        &self,
        look: RowLook,
        cx: &Context<SettingsPage>,
    ) -> AnyElement {
        drawing_row(look, secrets::draw(cx), cx)
    }
}

fn with_detail(look: RowLook, text: &'static str, cx: &App) -> RowLook {
    RowLook {
        detail: Some(detail_text(text, false, cx).into_any_element()),
        ..look
    }
}

fn colored(text: &'static str, color: Color, cx: &App) -> Div {
    div()
        .flex_none()
        .text_role(TextRole::Detail, cx)
        .text_color(hsla(color))
        .child(text)
}
