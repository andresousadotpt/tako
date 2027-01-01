use gpui::{
    AnyElement, App, Context, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, px,
};
use tako_protocol::learning_session::{Form, LearningSession};
use tako_protocol::repo_or_folder::RepoOrFolder;

use crate::labels::learning_session as texts;
use crate::learning_session::PickAnother;
use crate::learning_session::row::{Ground, framed, says, small, title};
use crate::parts::button::{ButtonKind, button};
use crate::parts::repo_badge::name_of_repo;
use crate::plan_card::{PlanCard, frame};

impl PlanCard {
    pub(super) fn to_learn(&self, own: &LearningSession, cx: &Context<PlanCard>) -> AnyElement {
        let form = own.form.unwrap_or(Form::TryFirst);
        let steps = texts::steps_of(form).into_iter().enumerate();
        let steps = steps.map(|(place, text)| says(format!("{}.  {text}", place + 1), cx));
        let go = if self.is_starting {
            ButtonKind::Waiting
        } else {
            ButtonKind::Primary
        };
        let go = button("go", texts::GO, go, cx)
            .debug_selector(|| "go".to_string())
            .on_click(cx.listener(|card, _, _, cx| card.go(cx)));
        let pick_another = button(
            "pick-another",
            texts::PICK_ANOTHER,
            ButtonKind::Secondary,
            cx,
        )
        .debug_selector(|| "pick-another".to_string())
        .on_click(cx.listener(|_, _, _, cx| cx.emit(PickAnother)));
        let card = framed(Ground::Plain, cx)
            .debug_selector(|| "plan-to-learn".to_string())
            .flex()
            .flex_col()
            .gap(px(4.))
            .px(px(15.))
            .py(px(11.))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap_x(px(15.))
                    .child(title(texts::PLAN, cx))
                    .child(small(texts::why_this_form(form), cx)),
            )
            .children(steps)
            .child(small(self.where_the_code_goes(own, cx), cx))
            .child(
                div()
                    .mt(px(6.))
                    .flex()
                    .gap(px(8.))
                    .child(go)
                    .child(pick_another),
            );
        let trouble = self.trouble.as_ref();
        div()
            .child(card)
            .children(trouble.map(|trouble| frame::trouble_line(trouble, cx)))
            .into_any_element()
    }

    fn where_the_code_goes(&self, own: &LearningSession, cx: &App) -> String {
        let info = self.live(cx).map(|live| live.info());
        let has_a_folder = info.is_some_and(|info| info.your_folders().next().is_some());
        if !has_a_folder {
            return texts::IN_A_SCRATCH_FOLDER.to_string();
        }
        let first = info.and_then(|info| info.repos_now().next());
        let Some(repo) = own.topic.repo.as_ref().or(first) else {
            return texts::IN_NEW_FILES.to_string();
        };
        match RepoOrFolder::of(Some(repo)) {
            RepoOrFolder::Repo => texts::in_a_copy_of(&name_of_repo(repo, cx)),
            RepoOrFolder::Folder => texts::IN_NEW_FILES.to_string(),
        }
    }
}
