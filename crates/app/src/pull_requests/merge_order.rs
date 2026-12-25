use gpui::{App, Div, InteractiveElement, IntoElement, ParentElement, Styled, div, px};
use tako_protocol::session::SessionInfo;
use tako_protocol::storage::RepoId;

use crate::labels::push;
use crate::parts::pull_request_chip::pull_request_chip;
use crate::parts::repo_badge::name_of_repo;
use crate::pull_requests::flow::PushFlow;
use crate::pull_requests::has_prs_to_open;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const ARROW: &str = "→";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chip {
    pub repo: RepoId,
    pub number: Option<u64>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MergeOrder {
    pub chips: Vec<Chip>,
    pub reason: Option<String>,
}

impl MergeOrder {
    pub fn of(flow: &PushFlow, info: &SessionInfo) -> MergeOrder {
        let chips = chips(flow, info);
        let reason = flow.latest().filter(|_| !chips.is_empty());
        MergeOrder {
            chips,
            reason: reason.and_then(|latest| latest.draft.order_reason.clone()),
        }
    }
}

fn chips(flow: &PushFlow, info: &SessionInfo) -> Vec<Chip> {
    let (Some(latest), Some(draft)) = (flow.latest(), flow.draft()) else {
        return Vec::new();
    };
    let has_opened = !latest.pull_requests.is_empty();
    if !has_opened && !has_prs_to_open(flow, info) {
        return Vec::new();
    }
    let number_of = |worktree| {
        let mut opened = latest.pull_requests.iter();
        let opened = opened.find(|opened| opened.worktree == worktree);
        opened.map(|opened| opened.number)
    };
    let chips: Vec<Chip> = draft
        .repos
        .iter()
        .map(|repo| (repo, number_of(repo.worktree.clone())))
        .filter(|(repo, number)| repo.included || number.is_some())
        .map(|(repo, number)| Chip {
            repo: repo.repo.clone(),
            number,
        })
        .collect();
    if chips.len() < 2 { Vec::new() } else { chips }
}

pub fn merge_order(order: &MergeOrder, cx: &App) -> Div {
    let palette = cx.palette();
    let reason = order.reason.clone().map(|reason| {
        div()
            .debug_selector(|| "merge-reason".to_string())
            .text_role(TextRole::Detail, cx)
            .text_color(hsla(palette.muted))
            .child(reason)
    });
    let shown = order.chips.iter().enumerate().flat_map(|(place, chip)| {
        let arrow = (place > 0).then(|| {
            div()
                .text_role(TextRole::Body, cx)
                .text_color(hsla(palette.faint))
                .child(ARROW)
                .into_any_element()
        });
        let name = name_of_repo(&chip.repo, cx);
        let label = match chip.number {
            Some(number) => format!("{name} #{number}"),
            None => name.clone(),
        };
        let chip = pull_request_chip(&chip.repo.0, label, cx)
            .debug_selector(move || format!("merge-{name}"))
            .into_any_element();
        arrow.into_iter().chain([chip])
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
            .child(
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
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .children(shown),
            )
            .children(reason),
    )
}
