use gpui::{
    Anchor, AnyElement, App, AppContext, Context, Div, Entity, InteractiveElement, IntoElement,
    ParentElement, StatefulInteractiveElement, Styled, Subscription, Window, div, px,
};
use gpui_component::button::{Button, ButtonCustomVariant, ButtonVariants};
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::popover::Popover;
use tako_protocol::storage::RepoId;
use tako_protocol::task::{PlanChange, StepId};

use crate::labels;
use crate::parts::dropdown::CHEVRON;
use crate::parts::hidden_characters::hidden_characters_note;
use crate::parts::raised::raised;
use crate::parts::repo_badge::{BadgeSize, all_repos_badge, name_of_repo, repo_badge};
use crate::plan_card::PlanCard;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EditedStep {
    InThePlan(StepId),
    New { after: Option<StepId> },
}

pub struct StepEdit {
    pub edited: EditedStep,
    pub is_saving: bool,
    repo: Option<RepoId>,
    input: Entity<InputState>,
    menu_is_open: bool,
    _events: Subscription,
}

impl StepEdit {
    pub fn open(
        edited: EditedStep,
        text: &str,
        repo: Option<RepoId>,
        window: &mut Window,
        cx: &mut Context<PlanCard>,
    ) -> StepEdit {
        let input = cx.new(|cx| InputState::new(window, cx).default_value(text.to_string()));
        input.update(cx, |input, cx| input.focus(window, cx));
        let events = cx.subscribe_in(&input, window, |card, _, event, window, cx| {
            if let InputEvent::PressEnter { .. } = event {
                card.save_edit(window, cx);
            }
        });
        StepEdit {
            edited,
            is_saving: false,
            repo,
            input,
            menu_is_open: false,
            _events: events,
        }
    }

    pub fn repo_name(&self, cx: &App) -> Option<String> {
        self.repo.as_ref().map(|repo| name_of_repo(repo, cx))
    }

    pub fn change(&self, cx: &App) -> PlanChange {
        let text = self.input.read(cx).value().to_string();
        let repo = self.repo.clone();
        match &self.edited {
            EditedStep::InThePlan(step) => PlanChange::Edit {
                step: step.clone(),
                text,
                repo,
            },
            EditedStep::New { after } => PlanChange::Add {
                text,
                repo,
                after: after.clone(),
            },
        }
    }
}

impl PlanCard {
    pub fn edit_row(&self, edit: &StepEdit, cx: &Context<PlanCard>) -> AnyElement {
        let palette = cx.palette();
        let help = match &edit.edited {
            EditedStep::InThePlan(_) => labels::task::ENTER_SAVES.to_string(),
            EditedStep::New { .. } => labels::task::new_step(edit.repo_name(cx).as_deref()),
        };
        let hidden = hidden_characters_note(
            "step-hidden-characters".to_string(),
            labels::hidden_characters_in(labels::task::STEP, &edit.input.read(cx).value()),
            cx,
        );
        let field = div()
            .debug_selector(|| "step-field".to_string())
            .flex()
            .flex_1()
            .min_w_0()
            .items_center()
            .h(px(28.))
            .px_2()
            .rounded(px(6.))
            .border_1()
            .border_color(hsla(palette.active))
            .bg(hsla(palette.background))
            .child(
                Input::new(&edit.input)
                    .appearance(false)
                    .p_0()
                    .text_role(TextRole::Body, cx),
            );
        div()
            .debug_selector(|| "step-edit".to_string())
            .on_action(cx.listener(PlanCard::cancel_edit))
            .flex()
            .flex_col()
            .gap_1p5()
            .pt(px(10.))
            .pr(px(14.))
            .pb_3()
            .pl(px(50.))
            .bg(hsla(palette.ice))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(self.repo_dropdown(edit, cx))
                    .child(field),
            )
            .children(hidden)
            .child(
                div()
                    .text_right()
                    .text_role(TextRole::Small, cx)
                    .text_color(hsla(palette.tako_blue_text))
                    .child(help),
            )
            .into_any_element()
    }

    fn repo_dropdown(&self, edit: &StepEdit, cx: &Context<PlanCard>) -> impl IntoElement {
        let palette = cx.palette();
        let variant = ButtonCustomVariant::new(cx)
            .color(hsla(palette.background))
            .foreground(hsla(palette.label))
            .hover(hsla(palette.fill))
            .active(hsla(palette.fill));
        let border = if edit.menu_is_open {
            palette.active
        } else {
            palette.border
        };
        let button = Button::new("step-repo")
            .debug_selector(|| "step-repo".to_string())
            .custom(variant)
            .bg(hsla(palette.background))
            .h(px(28.))
            .px_1p5()
            .rounded(px(6.))
            .border_1()
            .border_color(hsla(border))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_1()
                    .text_role(TextRole::Detail, cx)
                    .child(step_badge(edit.repo.as_ref(), BadgeSize::Medium, cx))
                    .child(CHEVRON),
            );
        let card = cx.entity().downgrade();
        let (menu_card, repos, picked) = (card.clone(), self.repos(cx), edit.repo.clone());
        Popover::new("step-repo-menu")
            .anchor(Anchor::TopLeft)
            .appearance(false)
            .open(edit.menu_is_open)
            .on_open_change(move |open, _, cx| {
                card.update(cx, |card, cx| card.open_repo_menu(*open, cx))
                    .ok();
            })
            .trigger(button)
            .content(move |_, _, cx| {
                let choices = repos.iter().cloned().map(Some).chain([None]);
                raised(10., cx)
                    .debug_selector(|| "step-repos".to_string())
                    .occlude()
                    .flex_col()
                    .w(px(176.))
                    .p_1()
                    .children(choices.map(|repo| {
                        let card = menu_card.clone();
                        let pick = repo.clone();
                        repo_row(repo.as_ref(), repo == picked, cx).on_click(
                            move |_, window, cx| {
                                card.update(cx, |card, cx| {
                                    card.pick_repo(pick.clone(), window, cx)
                                })
                                .ok();
                            },
                        )
                    }))
            })
    }

    fn open_repo_menu(&mut self, is_open: bool, cx: &mut Context<PlanCard>) {
        if let Some(edit) = self.edit.as_mut() {
            edit.menu_is_open = is_open;
            cx.notify();
        }
    }

    fn pick_repo(&mut self, repo: Option<RepoId>, window: &mut Window, cx: &mut Context<PlanCard>) {
        if let Some(edit) = self.edit.as_mut() {
            edit.repo = repo;
            edit.menu_is_open = false;
            edit.input.update(cx, |input, cx| input.focus(window, cx));
            cx.notify();
        }
    }
}

fn repo_row(repo: Option<&RepoId>, is_picked: bool, cx: &App) -> gpui::Stateful<Div> {
    let palette = cx.palette();
    let hover = hsla(palette.fill);
    let name = repo.map_or(labels::task::ALL_REPOS.to_string(), |repo| {
        name_of_repo(repo, cx)
    });
    let id = format!("step-repo-{name}");
    let selector = id.clone();
    let row = div()
        .id(gpui::SharedString::from(id))
        .debug_selector(move || selector)
        .flex()
        .flex_none()
        .items_center()
        .gap_2()
        .h(px(28.))
        .px_2()
        .rounded(px(6.))
        .cursor_pointer()
        .hover(move |style| style.bg(hover))
        .text_role(TextRole::Detail, cx)
        .text_color(hsla(palette.text))
        .child(step_badge(repo, BadgeSize::Medium, cx))
        .child(div().flex_1().min_w_0().truncate().child(name));
    if is_picked {
        row.bg(hover).child(
            div()
                .flex_none()
                .text_role(TextRole::Section, cx)
                .child("✓"),
        )
    } else {
        row
    }
}

pub fn step_badge(repo: Option<&RepoId>, size: BadgeSize, cx: &App) -> Div {
    match repo {
        Some(repo) => repo_badge(&repo.0, size, cx),
        None => all_repos_badge(size, cx),
    }
}
