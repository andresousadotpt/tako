use std::path::Path;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, Context, Div, InteractiveElement, IntoElement, KeyDownEvent, ParentElement,
    Role, Stateful, StatefulInteractiveElement, Styled, Window, div, px,
};
use tako_protocol::first_commit::{FirstCommitRow, WhyNotCommitted};
use tako_terminal::visible;

use super::{Card, Failure, Step};
use crate::focus::stays_inside;
use crate::folder_undo::UndoControls;
use crate::folder_undo::view::waits;
use crate::labels::first_commit::{
    FILES, IN_GITIGNORE, MAKE_IT_A_REPO, NOTHING_CHANGED, OWN_WORKTREES, SKIP_GIT, SKIP_MEANS,
    TRY_AGAIN, failed_title, look_again, no_files, row, title, what_tako_runs, why_not,
};
use crate::parts::check_box::{CheckBoxState, check_box};
use crate::parts::dialog::{dialog_box, title_line};
use crate::parts::error_line::ASK_AN_AGENT;
use crate::parts::failure::{output_box, red_title};
use crate::parts::question::from_anywhere;
use crate::pull_requests::draw::{main_button, note, other_button};
use crate::story_view::StoryView;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const ESCAPE: &str = "escape";
const WIDTH: f32 = 820.;
const ROW_HEIGHT: f32 = 28.;
const TALLEST_LIST: f32 = 10. * ROW_HEIGHT;

impl UndoControls<'_> {
    pub fn make_it_a_repo(&self, folder: &Path, cx: &App) -> AnyElement {
        let folder = folder.to_path_buf();
        let is_free = self.can_undo && self.repo_card.is_closed();
        self.outlined(
            "make-it-a-repo",
            MAKE_IT_A_REPO,
            is_free,
            cx,
            move |view, cx| {
                view.ask_to_make_a_repo(&folder, cx);
            },
        )
    }

    pub fn repo_card(&self, window: &Window, cx: &App) -> Option<AnyElement> {
        let card = self.repo_card.card()?;
        let view = self.view.clone();
        let content = match &card.step {
            Step::Asks | Step::Makes => self.question(card, cx),
            Step::Failed(failure) => self.failure(card, failure, cx),
        };
        let dialog = dialog_box("repo-card", WIDTH, cx)
            .track_focus(&card.focus)
            .map(|dialog| stays_inside(dialog, &card.focus))
            .on_key_down(move |event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == ESCAPE {
                    cx.stop_propagation();
                    view.update(cx, StoryView::skip_git).ok();
                }
            })
            .children(content);
        Some(from_anywhere("repo-card-scrim", dialog, window, cx))
    }

    fn question(&self, card: &Card, cx: &App) -> Vec<AnyElement> {
        let palette = cx.palette();
        let name = card.name();
        let what = div()
            .line_height(px(18.))
            .child(div().child(what_tako_runs(card.list.has_git)))
            .child(div().child(OWN_WORKTREES));
        let changed = card
            .has_changed
            .then(|| note(look_again(&name), palette.soon, cx))
            .map(|note| note.debug_selector(|| "first-commit-changed".to_string()));
        let mut content = vec![
            title_line(cx).child(title(&name)).into_any_element(),
            what.into_any_element(),
        ];
        content.extend(changed.map(IntoElement::into_any_element));
        if card.list.rows.is_empty() {
            content.push(note(no_files(&name), palette.muted, cx).into_any_element());
        } else {
            let heading = div()
                .text_role(TextRole::Label, cx)
                .text_color(hsla(palette.text))
                .child(FILES);
            content.push(heading.into_any_element());
            content.push(self.rows(card, cx).into_any_element());
            content.push(note(IN_GITIGNORE, palette.muted, cx).into_any_element());
        }
        content.push(self.answers(card, cx).into_any_element());
        content
    }

    fn rows(&self, card: &Card, cx: &App) -> Stateful<Div> {
        let palette = cx.palette();
        let rows = card.list.rows.iter().enumerate();
        div()
            .id("first-commit-files")
            .debug_selector(|| "first-commit-files".to_string())
            .flex()
            .flex_col()
            .py(px(4.))
            .max_h(px(TALLEST_LIST))
            .overflow_y_scroll()
            .rounded(px(6.))
            .border_1()
            .border_color(hsla(palette.border))
            .children(rows.map(|(place, row)| self.row(card, place, row, cx)))
    }

    fn row(&self, card: &Card, place: usize, listed: &FirstCommitRow, cx: &App) -> Stateful<Div> {
        let palette = cx.palette();
        let is_checked = card.is_checked(listed);
        let can_change = listed.is_up_to_you() && matches!(card.step, Step::Asks);
        let state = match (can_change, is_checked) {
            (true, true) => CheckBoxState::On,
            (true, false) => CheckBoxState::Off,
            (false, true) => CheckBoxState::Locked { is_checked },
            (false, false) => CheckBoxState::CantBeOn,
        };
        let check = |path: &str| {
            let path = path.to_string();
            self.acts(move |view: &mut StoryView, cx: &mut Context<StoryView>| {
                view.check(&path, cx);
            })
        };
        let selector = format!("first-commit-{}", listed.path);
        let box_selector = format!("check-{}", listed.path);
        let check_box = check_box(("first-commit-check", place), state, cx)
            .debug_selector(move || box_selector)
            .when(can_change, |one| one.on_click(check(&listed.path)));
        let color = if is_checked {
            palette.text
        } else {
            palette.muted
        };
        let why_color = match listed.why_not {
            Some(WhyNotCommitted::OftenHoldsSecrets) => palette.soon,
            _ => palette.muted,
        };
        let why = why_not(listed).map(|why| note(why, why_color, cx).flex_none());
        div()
            .id(("first-commit-row", place))
            .debug_selector(move || selector)
            .flex()
            .flex_none()
            .items_center()
            .gap(px(10.))
            .h(px(ROW_HEIGHT))
            .px(px(11.))
            .role(Role::CheckBox)
            .aria_label(visible(&listed.path))
            .aria_toggled(is_checked.into())
            .when(can_change, |one| {
                one.cursor_pointer().on_click(check(&listed.path))
            })
            .child(check_box)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_role(TextRole::Mono, cx)
                    .text_color(hsla(color))
                    .child(row(listed)),
            )
            .children(why)
    }

    fn answers(&self, card: &Card, cx: &App) -> Div {
        let makes = matches!(card.step, Step::Makes);
        let skip = if makes {
            waits("skip-git", SKIP_GIT, cx)
        } else {
            other_button("skip-git", SKIP_GIT, cx)
                .on_click(self.acts(StoryView::skip_git))
                .into_any_element()
        };
        let make = self.make_button("make-the-repo", MAKE_IT_A_REPO, !makes, cx);
        let means = note(SKIP_MEANS, cx.palette().muted, cx).flex_1().min_w_0();
        footer().child(means).child(skip).child(make)
    }

    fn failure(&self, card: &Card, failure: &Failure, cx: &App) -> Vec<AnyElement> {
        let palette = cx.palette();
        let output = output_box(
            "repo-card-output",
            failure.command.as_deref(),
            &failure.output,
            cx,
        );
        let ask_error = failure.ask_error.as_ref().map(|error| {
            note(error.clone(), palette.error, cx)
                .debug_selector(|| "repo-card-ask-error".to_string())
                .into_any_element()
        });
        let skip = other_button("skip-git", SKIP_GIT, cx).on_click(self.acts(StoryView::skip_git));
        let ask = other_button("repo-card-ask", ASK_AN_AGENT, cx)
            .on_click(self.acts(StoryView::ask_about_the_repo));
        let again = self.make_button("repo-card-again", TRY_AGAIN, true, cx);
        let buttons = footer().justify_end().child(skip).child(ask).child(again);
        let nothing_changed = (!card.may_have_a_repo).then(|| {
            note(NOTHING_CHANGED, palette.muted, cx)
                .debug_selector(|| "repo-card-nothing-changed".to_string())
                .into_any_element()
        });
        let mut content = vec![
            red_title(failed_title(&card.name()), cx).into_any_element(),
            output.into_any_element(),
        ];
        content.extend(nothing_changed);
        content.extend(ask_error);
        content.push(buttons.into_any_element());
        content
    }

    fn make_button(
        &self,
        id: &'static str,
        label: &'static str,
        is_free: bool,
        cx: &App,
    ) -> AnyElement {
        if !is_free || !self.can_undo {
            return waits(id, label, cx);
        }
        main_button(id, label, cx)
            .on_click(self.acts(StoryView::make_a_repo))
            .into_any_element()
    }
}

fn footer() -> Div {
    div().flex().items_center().gap_2().pt(px(10.))
}
