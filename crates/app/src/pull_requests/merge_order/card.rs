use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, AppContext, Context, Div, DragMoveEvent, Entity, FocusHandle,
    InteractiveElement, IntoElement, KeyBinding, MouseButton, ParentElement, Pixels, Render,
    SharedString, StatefulInteractiveElement, Styled, WeakEntity, Window, actions, div, px,
};
use tako_protocol::storage::RepoId;
use tako_protocol::types::SessionId;
use tako_terminal::address_to_open;

use crate::connection::Connection;
use crate::focus;
use crate::labels::push;
use crate::parts::button::NamedButton;
use crate::parts::pull_request_chip::pull_request_chip;
use crate::parts::raised::lifted;
use crate::parts::repo_badge::name_of_repo;
use crate::pull_requests::merge_order::moves::{self, Direction, Side};
use crate::pull_requests::merge_order::{Chip, MergeOrder};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const ARROW: &str = "→";
const KEY_CONTEXT: &str = "MergeOrder";
const LINE_WIDTH: Pixels = px(2.);
const LINE_FROM_THE_CHIP: Pixels = px(4.);
const LINE_PAST_THE_CHIP: Pixels = px(2.);

actions!(merge_order, [MergeEarlier, MergeLater]);

pub fn bind_keys(cx: &mut App) {
    let context = Some(KEY_CONTEXT);
    cx.bind_keys([
        KeyBinding::new("alt-left", MergeEarlier, context),
        KeyBinding::new("alt-right", MergeLater, context),
    ]);
}

pub struct MergeOrderCard {
    connection: Entity<Connection>,
    session: Option<SessionId>,
    order: MergeOrder,
    dragging: Option<Dragging>,
    focus: BTreeMap<PathBuf, FocusHandle>,
}

struct Dragging {
    worktree: PathBuf,
    over: Option<PathBuf>,
    lifted: WeakEntity<DraggedChip>,
}

#[derive(Clone)]
struct DraggedChip {
    worktree: PathBuf,
    repo: RepoId,
    label: String,
}

impl MergeOrderCard {
    pub fn new(connection: Entity<Connection>) -> MergeOrderCard {
        MergeOrderCard {
            connection,
            session: None,
            order: MergeOrder::default(),
            dragging: None,
            focus: BTreeMap::new(),
        }
    }

    pub fn order(&self) -> &MergeOrder {
        &self.order
    }

    pub fn show(
        &mut self,
        session: Option<SessionId>,
        order: MergeOrder,
        cx: &mut Context<MergeOrderCard>,
    ) {
        self.session = session;
        self.order = order;
        let chips = &self.order.chips;
        self.focus
            .retain(|worktree, _| chips.iter().any(|chip| chip.worktree == *worktree));
        for chip in chips {
            self.focus
                .entry(chip.worktree.clone())
                .or_insert_with(|| cx.focus_handle().tab_index(0).tab_stop(true));
        }
        cx.notify();
    }

    #[cfg(test)]
    pub fn focus_chip(&self, worktree: &Path, window: &mut Window, cx: &mut App) {
        if let Some(focus) = self.focus.get(worktree) {
            window.focus(focus, cx);
        }
    }

    #[cfg(test)]
    pub fn focused_chip(&self, window: &Window) -> Option<PathBuf> {
        let mut chips = self.focus.iter();
        let focused = chips.find(|(_, focus)| focus.is_focused(window));
        focused.map(|(worktree, _)| worktree.clone())
    }

    fn worktrees(&self) -> Vec<PathBuf> {
        let chips = self.order.chips.iter();
        chips.map(|chip| chip.worktree.clone()).collect()
    }

    fn move_to(&mut self, order: Option<Vec<PathBuf>>, cx: &mut Context<MergeOrderCard>) {
        self.dragging = None;
        cx.notify();
        let (Some(order), Some(session)) = (order, self.session.clone()) else {
            return;
        };
        if self.order.can_move {
            self.connection.update(cx, |connection, cx| {
                connection.merge_in_this_order(session, order, cx);
            });
        }
    }

    fn move_one_place(
        &mut self,
        worktree: &Path,
        direction: Direction,
        cx: &mut Context<MergeOrderCard>,
    ) {
        let order = moves::one_place(&self.worktrees(), worktree, direction);
        self.move_to(order, cx);
    }

    fn drop_on(&mut self, dropped: &Path, target: &Path, cx: &mut Context<MergeOrderCard>) {
        let order = moves::dropped_on(&self.worktrees(), dropped, target);
        self.move_to(order, cx);
    }

    fn lift(
        &mut self,
        dragged: &DraggedChip,
        cx: &mut Context<MergeOrderCard>,
    ) -> Entity<DraggedChip> {
        let lifted = cx.new(|_| dragged.clone());
        self.dragging = Some(Dragging {
            worktree: dragged.worktree.clone(),
            over: None,
            lifted: lifted.downgrade(),
        });
        cx.notify();
        lifted
    }

    fn dragged_over(
        &mut self,
        target: &Path,
        event: &DragMoveEvent<DraggedChip>,
        cx: &mut Context<MergeOrderCard>,
    ) {
        let Some(dragging) = &mut self.dragging else {
            return;
        };
        let is_over = event.bounds.contains(&event.event.position);
        let was_over = dragging.over.as_deref() == Some(target);
        if is_over != was_over {
            dragging.over = is_over.then(|| target.to_path_buf());
            cx.notify();
        }
    }

    fn dragging(&self, cx: &App) -> Option<&Dragging> {
        self.dragging
            .as_ref()
            .filter(|dragging| cx.has_active_drag() && dragging.lifted.upgrade().is_some())
    }

    fn landing_at(&self, chip: &Chip, cx: &App) -> Option<Side> {
        let dragging = self.dragging(cx)?;
        let over = dragging.over.as_deref()?;
        (over == chip.worktree)
            .then(|| moves::side_it_lands_on(&self.worktrees(), &dragging.worktree, over))?
    }

    fn place(&self, chip: &Chip, is_last: bool, cx: &Context<MergeOrderCard>) -> Div {
        let (over, target) = (chip.worktree.clone(), chip.worktree.clone());
        let is_dragged = self
            .dragging(cx)
            .is_some_and(|dragging| dragging.worktree == chip.worktree);
        let chip_or_its_place = div()
            .relative()
            .child(self.chip(chip, is_dragged, cx))
            .when(is_dragged, |place| place.child(empty_place(cx)))
            .children(self.landing_at(chip, cx).map(|side| landing_line(side, cx)));
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap_2()
            .child(chip_or_its_place)
            .when(!is_last, |place| place.pr_2().child(arrow(cx)))
            .on_drag_move(
                cx.listener(move |card, event, _, cx| card.dragged_over(&over, event, cx)),
            )
            .on_drop(cx.listener(move |card, dropped: &DraggedChip, _, cx| {
                card.drop_on(&dropped.worktree, &target, cx)
            }))
    }

    fn chip(&self, chip: &Chip, is_dragged: bool, cx: &Context<MergeOrderCard>) -> AnyElement {
        let name = name_of_repo(&chip.repo, cx);
        let label = match &chip.opened {
            Some(opened) => format!("{name} #{}", opened.number),
            None => name.clone(),
        };
        let dragged = DraggedChip {
            worktree: chip.worktree.clone(),
            repo: chip.repo.clone(),
            label: label.clone(),
        };
        let id = SharedString::from(format!("merge-{}", chip.worktree.display()));
        let url = chip.opened.as_ref().map(|opened| opened.url.clone());
        let opens = url.is_some();
        let active = hsla(cx.palette().active);
        let card = cx.weak_entity();
        let (earlier, later) = (chip.worktree.clone(), chip.worktree.clone());
        pull_request_chip(&chip.repo.0, label.clone(), cx)
            .id(id)
            .button_named(label)
            .debug_selector(move || format!("merge-{name}"))
            .when(is_dragged, |chip| chip.opacity(0.))
            .when(opens || self.order.can_move, |element| {
                element
                    .key_context(format!("{KEY_CONTEXT} {}", focus::BUTTON).as_str())
                    .when_some(self.focus.get(&chip.worktree), |element, focus| {
                        element.track_focus(focus)
                    })
                    .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
                    .focus_visible(move |style| style.border_color(active))
            })
            .when(self.order.can_move, |element| {
                element
                    .cursor_grab()
                    .on_drag(dragged, move |dragged, _, _, cx| {
                        card.update(cx, |card, cx| card.lift(dragged, cx))
                            .unwrap_or_else(|_| cx.new(|_| dragged.clone()))
                    })
                    .on_action(cx.listener(move |card, _: &MergeEarlier, _, cx| {
                        card.move_one_place(&earlier, Direction::Earlier, cx)
                    }))
                    .on_action(cx.listener(move |card, _: &MergeLater, _, cx| {
                        card.move_one_place(&later, Direction::Later, cx)
                    }))
            })
            .when_some(url, |element, url| {
                element.cursor_pointer().on_click(move |_, _, cx| {
                    if let Some(address) = address_to_open(&url) {
                        cx.open_url(&address);
                    }
                })
            })
            .into_any_element()
    }
}

fn arrow(cx: &App) -> Div {
    div()
        .text_role(TextRole::Body, cx)
        .text_color(hsla(cx.palette().faint))
        .child(ARROW)
}

fn empty_place(cx: &App) -> Div {
    div()
        .debug_selector(|| "empty-merge-place".to_string())
        .absolute()
        .inset_0()
        .rounded(px(6.))
        .border_1()
        .border_dashed()
        .border_color(hsla(cx.palette().border))
}

fn landing_line(side: Side, cx: &App) -> Div {
    let line = div()
        .debug_selector(|| "merge-landing-line".to_string())
        .absolute()
        .top(-LINE_PAST_THE_CHIP)
        .bottom(-LINE_PAST_THE_CHIP)
        .w(LINE_WIDTH)
        .rounded_full()
        .bg(hsla(cx.palette().active));
    let away = -(LINE_FROM_THE_CHIP + LINE_WIDTH);
    match side {
        Side::Before => line.left(away),
        Side::After => line.right(away),
    }
}

fn head(cx: &App) -> Div {
    let palette = cx.palette();
    div()
        .flex()
        .items_center()
        .justify_between()
        .child(
            div()
                .text_role(TextRole::Label, cx)
                .text_color(hsla(palette.text))
                .child(push::MERGE_IN_THIS_ORDER),
        )
        .child(
            div()
                .text_role(TextRole::Small, cx)
                .text_color(hsla(palette.faint))
                .child(push::EACH_PR_LINKS_THE_OTHERS),
        )
}

impl Render for MergeOrderCard {
    fn render(&mut self, _: &mut Window, cx: &mut Context<MergeOrderCard>) -> impl IntoElement {
        let palette = cx.palette();
        let chips = &self.order.chips;
        let places = chips
            .iter()
            .enumerate()
            .map(|(place, chip)| self.place(chip, place + 1 == chips.len(), cx));
        let reason = self.order.reason.clone().map(|reason| {
            div()
                .debug_selector(|| "merge-reason".to_string())
                .text_role(TextRole::Detail, cx)
                .text_color(hsla(palette.muted))
                .child(reason)
        });
        div().w_full().p_4().bg(hsla(palette.background)).child(
            div()
                .debug_selector(|| "merge-order".to_string())
                .flex()
                .flex_col()
                .gap(px(10.))
                .p(px(14.))
                .rounded(px(10.))
                .border_1()
                .border_color(hsla(palette.border))
                .bg(hsla(palette.subtle))
                .child(head(cx))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_y_2()
                        .children(places),
                )
                .children(reason),
        )
    }
}

impl Render for DraggedChip {
    fn render(&mut self, _: &mut Window, cx: &mut Context<DraggedChip>) -> impl IntoElement {
        lifted(pull_request_chip(&self.repo.0, self.label.clone(), cx), cx)
    }
}
