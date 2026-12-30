use gpui::{
    AnyElement, App, ClickEvent, Context, Div, EventEmitter, InteractiveElement, IntoElement,
    ParentElement, SharedString, Stateful, StatefulInteractiveElement, Styled, div, px,
};
use tako_protocol::evidence::{Evidence, EvidenceVerdict, file_and_line};
use tako_protocol::task::{LoopRunState, RunStageArmState, Task};
use tako_terminal::visible;

use super::{PeekAnyway, SidePane, Tab};
use crate::editor::view::OpenInEditor;
use crate::guess_card::cover::cover;
use crate::labels::evidence as labels;
use crate::labels::guess::findings;
use crate::parts::button::NamedButton;
use crate::parts::covered::covered_cards;
use crate::parts::empty_tab::empty_tab;
use crate::parts::repo_badge::{BadgeSize, badge_unless_scratch};
use crate::parts::tabs::tab;
use crate::parts::tag::{TagKind, tag};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

impl EventEmitter<OpenInEditor> for SidePane {}

impl SidePane {
    fn task_with_evidence<'a>(&self, cx: &'a App) -> Option<&'a Task> {
        let task = self.info(cx)?.task.as_ref()?;
        let shows_it = task.run.as_ref().is_some_and(|run| run.shows_evidence);
        shows_it.then_some(task)
    }

    pub(super) fn follow_the_evidence(&mut self, cx: &App) {
        let shows_evidence = self.task_with_evidence(cx).is_some();
        if shows_evidence && !self.showed_evidence && self.tab == Tab::Story {
            self.tab = Tab::Evidence;
        } else if !shows_evidence && self.tab == Tab::Evidence {
            self.tab = Tab::default();
        }
        self.showed_evidence = shows_evidence;
    }

    pub(super) fn evidence_tab(
        &self,
        open_tab: Option<Tab>,
        cx: &Context<SidePane>,
    ) -> Option<Stateful<Div>> {
        let count = self.task_with_evidence(cx)?.evidence.len();
        let count = (count > 0).then(|| SharedString::from(count.to_string()));
        let is_open = open_tab == Some(Tab::Evidence);
        let tab = tab("evidence-tab", labels::EVIDENCE, count, is_open, cx);
        Some(tab.on_click(cx.listener(|pane, _, _, cx| pane.pick(Tab::Evidence, cx))))
    }

    pub(super) fn evidence(&self, cx: &Context<SidePane>) -> AnyElement {
        let Some(task) = self.task_with_evidence(cx) else {
            return div().into_any_element();
        };
        if task.evidence.is_empty() {
            let text = labels::testing(arms_at_work(task));
            return empty_tab(labels::NONE_YET, text, Vec::new(), cx)
                .debug_selector(|| "no-evidence".to_string())
                .into_any_element();
        }
        if task.guess_to_wait_for().is_some() {
            let peek = cx.listener(|_, _: &ClickEvent, _, cx| cx.emit(PeekAnyway));
            let how_much = findings(task.evidence.len());
            return cover(how_much, covered_cards(cx), peek, cx).into_any_element();
        }
        let causes = task.evidence.iter().filter(|one| one.is_the_cause());
        let others = task.evidence.iter().filter(|one| !one.is_the_cause());
        let cards = causes.chain(others).enumerate();
        div()
            .id("evidence")
            .debug_selector(|| "evidence".to_string())
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .gap(px(10.))
            .p(px(12.))
            .overflow_y_scroll()
            .children(cards.map(|(at, one)| self.finding(at, one, cx)))
            .children(ended_with_no_cause(task).then(|| not_proven(cx)))
            .into_any_element()
    }

    fn finding(&self, at: usize, evidence: &Evidence, cx: &Context<SidePane>) -> Div {
        let palette = cx.palette();
        let (behind, border) = if evidence.is_the_cause() {
            (palette.ice, palette.ice_strong)
        } else {
            (palette.raised, palette.border)
        };
        let code = evidence.code.as_deref().map(|code| {
            div()
                .mt(px(4.))
                .px(px(10.))
                .py(px(6.))
                .rounded(px(6.))
                .bg(hsla(palette.fill))
                .text_role(TextRole::Mono, cx)
                .text_color(hsla(palette.text))
                .child(visible(code))
        });
        let idea = evidence.idea.as_ref().map(|idea| {
            div()
                .text_role(TextRole::Detail, cx)
                .text_color(hsla(palette.muted))
                .child(labels::idea(idea))
        });
        div()
            .debug_selector(move || format!("finding-{at}"))
            .flex()
            .flex_none()
            .flex_col()
            .gap(px(6.))
            .p(px(14.))
            .rounded(px(10.))
            .border_1()
            .border_color(hsla(border))
            .bg(hsla(behind))
            .child(head(evidence, cx))
            .children(idea)
            .child(
                div()
                    .text_role(TextRole::Body, cx)
                    .text_color(hsla(palette.text))
                    .child(visible(&evidence.text)),
            )
            .children(code)
            .child(self.source(at, evidence, cx))
    }

    fn source(&self, at: usize, evidence: &Evidence, cx: &Context<SidePane>) -> Div {
        let palette = cx.palette();
        let words = evidence.source.split_whitespace().enumerate();
        div()
            .flex()
            .flex_wrap()
            .gap_x(px(7.))
            .mt(px(2.))
            .text_role(TextRole::MonoSmall, cx)
            .text_color(hsla(palette.muted))
            .children(words.map(|(place, word)| {
                let shown = visible(word);
                let Some(file) = self.file_at(evidence, word, cx) else {
                    return div().child(shown).into_any_element();
                };
                let selector = format!("source-{at}-{place}");
                div()
                    .id(SharedString::from(selector.clone()))
                    .button_named(shown.clone())
                    .debug_selector(move || selector)
                    .cursor_pointer()
                    .text_color(hsla(palette.tako_blue_text))
                    .hover(|style| style.underline())
                    .on_click(cx.listener(move |_, _, _, cx| cx.emit(file.clone())))
                    .child(shown)
                    .into_any_element()
            }))
    }

    fn file_at(&self, evidence: &Evidence, word: &str, cx: &App) -> Option<OpenInEditor> {
        let (path, line) = file_and_line(word)?;
        let folder = self.info(cx)?.folder_of(&evidence.repo)?;
        Some(OpenInEditor::at_line(folder.join(path), line))
    }
}

fn head(evidence: &Evidence, cx: &App) -> Div {
    let kind = match evidence.verdict {
        EvidenceVerdict::Supports => TagKind::Filled,
        EvidenceVerdict::Against => TagKind::Quiet,
        EvidenceVerdict::Cause => TagKind::Outline,
    };
    div()
        .flex()
        .items_center()
        .gap(px(10.))
        .child(
            div()
                .text_role(TextRole::Label, cx)
                .text_color(hsla(cx.palette().text))
                .child(visible(&evidence.by.name)),
        )
        .child(tag(labels::verdict(evidence.verdict), kind, cx))
        .child(div().flex_1())
        .children(badge_unless_scratch(
            &evidence.repo.0,
            BadgeSize::Medium,
            cx,
        ))
}

fn not_proven(cx: &App) -> Div {
    let palette = cx.palette();
    div()
        .debug_selector(|| "no-cause".to_string())
        .flex_none()
        .px(px(14.))
        .py(px(11.))
        .rounded(px(10.))
        .border_1()
        .border_color(hsla(palette.border))
        .bg(hsla(palette.subtle))
        .text_role(TextRole::Detail, cx)
        .text_color(hsla(palette.muted))
        .child(labels::NOT_PROVEN)
}

fn arms_at_work(task: &Task) -> usize {
    let stages = task.run.iter().flat_map(|run| &run.stages);
    let arms = stages.flat_map(|stage| &stage.arms);
    arms.filter(|arm| arm.state == RunStageArmState::Working)
        .count()
}

fn ended_with_no_cause(task: &Task) -> bool {
    let has_a_cause = task.evidence.iter().any(Evidence::is_the_cause);
    let state = task.run.as_ref().map(|run| &run.state);
    let has_ended = matches!(
        state,
        Some(LoopRunState::WaitsForYou { .. } | LoopRunState::Done)
    );
    has_ended && !has_a_cause
}
