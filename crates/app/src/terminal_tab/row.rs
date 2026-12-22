use gpui::prelude::FluentBuilder;
use gpui::{
    Context, Div, InteractiveElement, IntoElement, ParentElement, SharedString, Stateful,
    StatefulInteractiveElement, Styled, div, px,
};
use tako_app::terminal::ListedTerminal;

use super::places::place_of;
use super::{ItemKey, TerminalTab};
use crate::labels;
use crate::parts::repo_badge::{BadgeSize, repo_badge};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const HEIGHT: f32 = 36.;
const ITEM_HEIGHT: f32 = 26.;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ending {
    Failed(String),
    Quiet(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub key: ItemKey,
    pub badge: String,
    pub title: SharedString,
    pub ending: Option<Ending>,
}

impl TerminalTab {
    pub(super) fn shown_items(&self, cx: &Context<TerminalTab>) -> Vec<Item> {
        let info = self.info(cx);
        let terminals = self.terminals(cx).iter().map(|listed| Item {
            key: ItemKey::Terminal(listed.key.clone()),
            badge: place_of(&listed.terminal.folder, info).badge,
            title: listed.terminal.title.clone().into(),
            ending: ending_of(listed),
        });
        let failed = self.failed_starts().iter().map(|failed| Item {
            key: ItemKey::FailedStart(failed.number),
            badge: place_of(&failed.folder, info).badge,
            title: failed.title.clone().into(),
            ending: None,
        });
        terminals.chain(failed).collect()
    }

    pub(super) fn row(&self, cx: &Context<TerminalTab>) -> impl IntoElement {
        let palette = cx.palette();
        let picked = self.picked(cx);
        div()
            .debug_selector(|| "terminal-row".to_string())
            .flex()
            .flex_none()
            .items_center()
            .gap_1()
            .h(px(HEIGHT))
            .px_3()
            .overflow_hidden()
            .bg(hsla(palette.subtle))
            .border_b_1()
            .border_color(hsla(palette.border))
            .children(
                self.shown_items(cx)
                    .into_iter()
                    .enumerate()
                    .map(|(place, item)| {
                        let is_picked = picked.as_ref() == Some(&item.key);
                        self.item(place, item, is_picked, cx)
                    }),
            )
    }

    fn item(
        &self,
        place: usize,
        item: Item,
        is_picked: bool,
        cx: &Context<TerminalTab>,
    ) -> Stateful<Div> {
        let palette = cx.palette();
        let fill = hsla(palette.fill);
        let (role, color) = if is_picked {
            (TextRole::Button, palette.text)
        } else {
            (TextRole::Detail, palette.muted)
        };
        let key = item.key.clone();
        div()
            .id(("terminal-item", place))
            .debug_selector(move || format!("terminal-item-{place}"))
            .flex()
            .flex_none()
            .items_center()
            .gap(px(6.))
            .h(px(ITEM_HEIGHT))
            .px(px(7.))
            .rounded(px(6.))
            .border_1()
            .text_role(role, cx)
            .text_color(hsla(color))
            .cursor_pointer()
            .map(|chip| match is_picked {
                true => chip
                    .border_color(hsla(palette.border))
                    .bg(hsla(palette.background)),
                false => chip
                    .border_color(gpui::transparent_black())
                    .hover(move |style| style.bg(fill)),
            })
            .on_click(cx.listener(move |tab, _, _, cx| tab.pick(key.clone(), cx)))
            .child(repo_badge(&item.badge, BadgeSize::Small, cx))
            .child(item.title)
            .children(item.ending.map(|ending| ending_label(&ending, cx)))
    }
}

fn ending_of(listed: &ListedTerminal) -> Option<Ending> {
    if listed.ended_in_a_crash() {
        return Some(Ending::Quiet(labels::ENDED.to_string()));
    }
    let exit = listed.terminal.exit?;
    let label = labels::short_exit(exit);
    Some(match exit {
        tako_protocol::terminal::TerminalExit::Code(0) => Ending::Quiet(label),
        _ => Ending::Failed(label),
    })
}

fn ending_label(ending: &Ending, cx: &Context<TerminalTab>) -> Div {
    let palette = cx.palette();
    let (label, color) = match ending {
        Ending::Failed(label) => (label, palette.error),
        Ending::Quiet(label) => (label, palette.muted),
    };
    div()
        .text_role(TextRole::Small, cx)
        .text_color(hsla(color))
        .child(label.clone())
}
