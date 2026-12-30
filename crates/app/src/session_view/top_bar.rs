use std::path::{Path, PathBuf};

use gpui::prelude::FluentBuilder;
use gpui::{
    App, Context, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement,
    Styled, Window, div, px,
};
use gpui_component::Icon;
use gpui_component::select::Select;
use gpui_kit_assets::IconName;
use tako_protocol::session::SessionInfo;
use tako_protocol::task::{PlanState, Task};
use tako_protocol::types::SessionId;

use super::{SessionView, is_narrow};
use crate::labels;
use crate::link_state::LinkState;
use crate::open_in_terminal;
use crate::parts::button::{ButtonKind, button};
use crate::plan_card::foot::go_button;
use crate::pull_requests::{Offer, card, what_you_can_push};
use crate::session_header::fit::{Shape, Widths};
use crate::session_header::folders::{BarFolder, folder_badge, more_folders};
use crate::session_header::widths::{BarContent, widths};
use crate::session_header::{self, StopAll};
use crate::sessions;
use crate::sidebar;
use crate::theme::off_field::off_fill;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

struct PushButton {
    offer: Offer,
    id: &'static str,
    label: String,
    is_on: bool,
}

fn push_button(push: PushButton, cx: &Context<SessionView>) -> impl IntoElement {
    let kind = match push.offer {
        _ if !push.is_on => ButtonKind::Disabled,
        Offer::OpenMorePrs(_) => ButtonKind::Secondary,
        Offer::OpenPrs | Offer::PushChanges => ButtonKind::Primary,
    };
    button(push.id, push.label, kind, cx)
        .debug_selector(|| push.id.to_string())
        .when(kind != ButtonKind::Secondary, |button| {
            button.text_role(TextRole::Button, cx)
        })
        .when(push.is_on, |button| {
            button.on_click(cx.listener(move |view, _, _, cx| view.take_the_offer(push.offer, cx)))
        })
}

fn tokens_of(info: &SessionInfo) -> Option<String> {
    let of_each_arm = info.arms.iter().filter_map(|arm| arm.usage?.tokens);
    of_each_arm
        .reduce(u64::saturating_add)
        .map(labels::usage::tokens_used)
}

impl SessionView {
    pub(super) fn header(
        &self,
        session: &SessionId,
        info: Option<&SessionInfo>,
        window: &Window,
        cx: &Context<SessionView>,
    ) -> impl IntoElement {
        let title = sessions::title_of(session, self.connection.read(cx).sessions());
        let Some(info) = info else {
            return session_header::top_bar(session_header::title(title, None, cx), cx)
                .debug_selector(|| "session-header".to_string())
                .child(session_header::drag_space());
        };
        let folders = self.bar_folders(info, cx);
        let go = self.go_in_the_top_bar(cx);
        let push = self.push_in_the_top_bar(info, cx);
        let stop_all = StopAll::of(&info.arms, self.stopping_all);
        let tokens = tokens_of(info);
        let content = BarContent {
            room: f32::from(window.viewport_size().width) - sidebar::WIDTH,
            title: &title,
            folders: &folders,
            mode: self.setting_mode.unwrap_or(info.mode).name(),
            tokens: tokens.as_deref(),
            has_stop_all: stop_all.shows,
            has_go: go.is_some(),
            push: push.as_ref().map(|button| button.label.as_str()),
        };
        let widths = widths(&content, window, cx);
        let shape = widths.shape(is_narrow(window));
        let (shown, hidden) = folders.split_at(shape.shown_folders);
        let title_room = widths.room_for_the_title(&shape);
        let cut = (title_room < widths.title).then_some(title_room);
        session_header::top_bar(session_header::title(title, cut, cx), cx)
            .debug_selector(|| "session-header".to_string())
            .children(
                shown
                    .iter()
                    .map(|folder| folder_badge(folder, shape.folders, cx)),
            )
            .children((!hidden.is_empty()).then(|| more_folders(hidden)))
            .child(self.add_folder_button(cx))
            .child(session_header::drag_space())
            .child(self.mode_picker(&shape, &widths, cx))
            .children(
                stop_all
                    .shows
                    .then(|| self.stop_all_button(stop_all, cx).into_any_element()),
            )
            .children(
                tokens
                    .filter(|_| shape.shows_tokens)
                    .map(|tokens| session_header::tokens_used(tokens, cx)),
            )
            .child(self.terminal_button(info, &shape, cx))
            .children(go.map(|is_on| {
                go_button("go-in-the-top-bar", is_on, cx).on_click(
                    cx.listener(|view, _, _, cx| view.plan_card.update(cx, |card, cx| card.go(cx))),
                )
            }))
            .children(push.map(|push| push_button(push, cx)))
    }

    fn add_folder_button(&self, cx: &Context<SessionView>) -> impl IntoElement {
        let view = cx.entity().downgrade();
        session_header::add_folder_button(
            self.adding_folder,
            move |_, cx| {
                view.update(cx, |view, cx| view.add_folder(cx)).ok();
            },
            cx,
        )
    }

    fn mode_picker(
        &self,
        shape: &Shape,
        widths: &Widths,
        cx: &Context<SessionView>,
    ) -> impl IntoElement {
        let (prefix, width) = if shape.mode_has_prefix {
            (labels::MODE_PREFIX, widths.mode.with_prefix)
        } else {
            ("", widths.mode.short)
        };
        let is_off = self.setting_mode.is_some();
        div()
            .debug_selector(|| "mode-picker".to_string())
            .flex_none()
            .w(px(width))
            .child(
                Select::new(&self.mode_select)
                    .title_prefix(prefix)
                    .icon(Icon::new(IconName::ChevronDown).size(px(12.)))
                    .menu_width(px(420.))
                    .h(px(28.))
                    .px(px(10.))
                    .rounded(px(6.))
                    .text_role(TextRole::Detail, cx)
                    .text_color(hsla(cx.palette().text_soft))
                    .disabled(is_off)
                    .when(is_off, |select| {
                        select.bg(off_fill(cx)).text_color(hsla(cx.palette().muted))
                    }),
            )
    }

    fn stop_all_button(&self, stop_all: StopAll, cx: &Context<SessionView>) -> impl IntoElement {
        session_header::stop_all_button(
            stop_all,
            self.asking_to_stop_all,
            cx.entity().downgrade(),
            cx,
        )
    }

    fn terminal_button(
        &self,
        info: &SessionInfo,
        shape: &Shape,
        cx: &Context<SessionView>,
    ) -> impl IntoElement {
        let view = cx.entity().downgrade();
        open_in_terminal::header_button(
            &self.terminal_box,
            shape.terminal,
            !info.arms.is_empty(),
            move |window, cx| {
                view.update(cx, |view, cx| view.toggle_the_terminal_box(window, cx))
                    .ok();
            },
            cx,
        )
    }

    fn go_in_the_top_bar(&self, cx: &App) -> Option<bool> {
        let card = self.plan_card.read(cx);
        if card.waits_for_your_guess(cx) {
            return None;
        }
        (card.state(cx)? != PlanState::Approved).then(|| card.has_something_to_run(cx))
    }

    pub(super) fn push_label(&self, info: &SessionInfo, cx: &App) -> Option<String> {
        Some(self.push_in_the_top_bar(info, cx)?.label)
    }

    pub(super) fn what_you_can_push(&self, info: &SessionInfo, cx: &App) -> Option<Offer> {
        let flow = self.connection.read(cx).push_flow(self.session.as_ref()?)?;
        what_you_can_push(flow, info)
    }

    fn push_in_the_top_bar(&self, info: &SessionInfo, cx: &App) -> Option<PushButton> {
        let session = self.session.as_ref()?;
        let flow = self.connection.read(cx).push_flow(session)?;
        let offer = self.what_you_can_push(info, cx)?;
        let has_your_part = info.task.as_ref().and_then(Task::open_blank).is_some();
        let (id, label) = match offer {
            Offer::OpenPrs => {
                let draft = flow.draft()?;
                let count = draft.repos.iter().filter(|repo| repo.included).count();
                ("open-prs", labels::push::open_prs(count))
            }
            Offer::PushChanges => ("push-changes", labels::push::PUSH_CHANGES.to_string()),
            Offer::OpenMorePrs(count) => ("open-more-prs", labels::push::open_more_prs(count)),
        };
        Some(PushButton {
            offer,
            id,
            label,
            is_on: !card::shows(flow) && !flow.is_busy() && !has_your_part,
        })
    }

    #[cfg(test)]
    pub fn branches_in_the_bar(&self, cx: &App) -> Vec<Option<String>> {
        let info = self.live(cx).map(|live| live.info());
        let folders = info
            .map(|info| self.bar_folders(info, cx))
            .unwrap_or_default();
        folders.into_iter().map(|folder| folder.branch).collect()
    }

    fn bar_folders(&self, info: &SessionInfo, cx: &App) -> Vec<BarFolder> {
        info.your_folders()
            .map(|folder| BarFolder {
                path: folder.clone(),
                branch: self
                    .branch_of_an_arm(info, folder, cx)
                    .or_else(|| self.branches.get(folder).cloned()),
            })
            .collect()
    }

    fn branch_of_an_arm(&self, info: &SessionInfo, folder: &Path, cx: &App) -> Option<String> {
        let repo = info.newest_repo_of(folder)?;
        let shown = self.shown_arm(cx);
        let in_the_repo = info.arms.iter().filter(|arm| arm.repo == *repo);
        let with_a_branch = in_the_repo.filter(|arm| arm.branch.is_some());
        let arm = with_a_branch.max_by_key(|arm| shown.as_ref() == Some(&arm.arm))?;
        arm.branch.clone()
    }

    pub(super) fn load_branches(&mut self, cx: &mut Context<SessionView>) {
        let connection = self.connection.read(cx);
        if connection.state() != LinkState::Connected {
            return;
        }
        let generation = connection.generation();
        let folders: Vec<PathBuf> = self
            .live(cx)
            .map(|live| live.info().your_folders().cloned().collect())
            .unwrap_or_default();
        let wanted = Some((generation, folders.clone()));
        if self.branches_read_for == wanted {
            return;
        }
        let known = self
            .branches_read_for
            .take()
            .filter(|(read_in, _)| *read_in == generation)
            .map(|(_, folders)| folders)
            .unwrap_or_default();
        self.branches_read_for = wanted;
        for folder in folders {
            if !known.contains(&folder) {
                self.load_branch(folder, cx);
            }
        }
    }

    fn load_branch(&mut self, folder: PathBuf, cx: &mut Context<SessionView>) {
        let loading = self.connection.update(cx, |connection, cx| {
            connection.repo_branch(folder.clone(), cx)
        });
        cx.spawn(async move |view, cx| {
            let branch = loading.await.ok().and_then(|read| read.branch);
            view.update(cx, |view, cx| {
                match branch {
                    Some(branch) => view.branches.insert(folder, branch),
                    None => view.branches.remove(&folder),
                };
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}
