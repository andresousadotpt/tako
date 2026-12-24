use gpui::{
    AnyElement, Context, Div, InteractiveElement, IntoElement, ParentElement, SharedString,
    Stateful, StatefulInteractiveElement, Styled, div,
};

use super::{ApplyTheEdits, CancelTheEdits, EditPreview, KEY_CONTEXT, News, State};
use crate::editor::language_server::edits::asking::Wanted;
use crate::editor::language_server::edits::labels;
use crate::editor::view::EditorView;
use crate::parts::banner::{Banner, Tone, banner};
use crate::parts::button::{ButtonKind, button};
use crate::parts::edit_preview::{Title, edit_preview_foot, edit_preview_head};
use crate::parts::error_line::ASK_AN_AGENT;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

impl EditPreview {
    fn is_making(&self) -> bool {
        matches!(self.state, State::ToMake | State::Making)
    }

    fn title(&self) -> Title {
        match &self.asked.wanted {
            Wanted::Rename { old, new, .. } => Title::Rename {
                old: old.clone().into(),
                new: new.clone().into(),
            },
            Wanted::Fix(fix) => Title::Fix(fix.title.clone().into()),
        }
    }

    fn counts(&self) -> Option<SharedString> {
        let set = self.set.as_ref().filter(|_| !self.is_making())?;
        let files = labels::counted(set.files.len(), "file");
        Some(match self.asked.wanted {
            Wanted::Rename { .. } => {
                let places = labels::counted(set.places, "place");
                format!("{places} in {files}").into()
            }
            Wanted::Fix(_) => files.into(),
        })
    }

    fn what_apply_does(&self, is_narrow: bool) -> &'static str {
        match self.asked.wanted {
            Wanted::Rename { .. } if !is_narrow => labels::NOTHING_CHANGES_YET_AND_UNDO,
            Wanted::Rename { .. } | Wanted::Fix(_) => labels::NOTHING_CHANGES_YET,
        }
    }
}

impl EditorView {
    pub(in crate::editor) fn render_the_preview(
        &self,
        cx: &Context<EditorView>,
    ) -> Option<AnyElement> {
        let preview = self.shown_preview()?;
        let body = match preview.set.as_ref().filter(|_| !preview.is_making()) {
            Some(set) => set.diffs.render(cx).into_any_element(),
            None => making_the_preview(cx).into_any_element(),
        };
        let can_apply = self.can_apply(preview, cx);
        let foot = preview.what_apply_does(self.has_the_whole_area());
        let shown = div()
            .id("edit-preview")
            .debug_selector(|| "edit-preview".to_string())
            .key_context(KEY_CONTEXT)
            .track_focus(&preview.keys)
            .on_action(cx.listener(|view, _: &CancelTheEdits, window, cx| {
                view.cancel_the_edits(window, cx);
            }))
            .on_action(cx.listener(|view, _: &ApplyTheEdits, window, cx| {
                view.apply_the_edits(window, cx);
            }))
            .flex()
            .flex_col()
            .size_full()
            .bg(hsla(cx.palette().background))
            .child(edit_preview_head(
                &preview.title(),
                preview.counts(),
                self.buttons_in_the_head(preview, cx),
                cx,
            ))
            .children(self.preview_banner(preview, cx))
            .child(div().flex_1().min_h_0().child(body))
            .child(edit_preview_foot(foot, can_apply, cx));
        Some(shown.into_any_element())
    }

    fn buttons_in_the_head(
        &self,
        preview: &EditPreview,
        cx: &Context<EditorView>,
    ) -> Vec<Stateful<Div>> {
        if self.arm_in_the_way(preview, cx).is_some() {
            return Vec::new();
        }
        let disabled = || labeled("apply-edits", labels::APPLY, ButtonKind::Disabled, cx);
        match (preview.state, &preview.news) {
            (State::Applying, _) => {
                let cancel = labeled("cancel-edits", labels::CANCEL, ButtonKind::Waiting, cx);
                vec![cancel, disabled()]
            }
            (State::Ready, Some(News::CantSave(_))) => vec![cancel_button(cx)],
            (State::Ready, _) => {
                vec![
                    cancel_button(cx),
                    apply_button("apply-edits", labels::APPLY, cx),
                ]
            }
            (State::ToMake | State::Making | State::WaitingForTheArm, _) => {
                vec![cancel_button(cx), disabled()]
            }
        }
    }

    fn preview_banner(
        &self,
        preview: &EditPreview,
        cx: &Context<EditorView>,
    ) -> Option<impl IntoElement + use<>> {
        let question = |title: String, detail: &'static str| Banner {
            tone: Tone::Question,
            title: title.into(),
            detail: detail.into(),
            ask_error: None,
        };
        let (shown, buttons) = match (self.arm_in_the_way(preview, cx), &preview.news) {
            (Some(arm), _) if preview.state == State::WaitingForTheArm => {
                let shown = question(labels::waiting_for(&arm), labels::MAKES_IT_AGAIN);
                (shown, vec![cancel_button(cx)])
            }
            (Some(arm), _) => {
                let shown = question(labels::works_here(&arm), labels::APPLY_AFTER_ITS_TURN);
                let wait = labels::SHOW_IT_WHEN_ITS_DONE;
                let wait = labeled("wait-for-the-arm", wait, ButtonKind::Primary, cx)
                    .on_click(cx.listener(|view, _, _, cx| view.wait_for_the_arm(cx)));
                (shown, vec![cancel_button(cx), wait])
            }
            (None, _) if preview.is_making() => return None,
            (None, Some(News::Changed(name))) => {
                let shown = question(labels::look_again(name), labels::THIS_IS_THE_NEW_CHANGE);
                (shown, Vec::new())
            }
            (None, Some(News::CantSave(stopped))) => {
                let shown = Banner {
                    tone: Tone::Error,
                    title: labels::cant_change(stopped).into(),
                    detail: labels::after_a_stop(stopped).into(),
                    ask_error: self.ask_error_about(&stopped.path),
                };
                let ask = labeled("ask-about-edits", ASK_AN_AGENT, ButtonKind::Secondary, cx)
                    .on_click(cx.listener(|view, _, _, cx| view.ask_about_the_edits(cx)));
                let again = apply_button("try-the-edits-again", labels::TRY_AGAIN, cx);
                (shown, vec![ask, again])
            }
            (None, None) => return None,
        };
        let shown = banner(shown, buttons, cx);
        Some(shown.debug_selector(|| "edit-preview-banner".to_string()))
    }

    #[cfg(test)]
    pub fn preview_text(&self, cx: &gpui::App) -> Option<String> {
        let preview = self.shown_preview()?;
        let title = match &preview.asked.wanted {
            Wanted::Rename { old, new, .. } => format!("Rename {old} to {new}"),
            Wanted::Fix(fix) => fix.title.clone(),
        };
        let counts = preview.counts().map(|counts| format!("  {counts}"));
        let mut lines = vec![title + &counts.unwrap_or_default()];
        match (self.arm_in_the_way(preview, cx), &preview.news) {
            (Some(arm), _) if preview.state == State::WaitingForTheArm => {
                lines.push(labels::waiting_for(&arm));
            }
            (Some(arm), _) => lines.push(labels::works_here(&arm)),
            (None, Some(News::Changed(name))) => lines.push(labels::look_again(name)),
            (None, Some(News::CantSave(stopped))) => {
                lines.push(labels::cant_change(stopped));
                lines.push(labels::after_a_stop(stopped));
            }
            (None, None) => {}
        }
        match preview.set.as_ref().filter(|_| !preview.is_making()) {
            Some(set) => lines.extend(set.diffs.text()),
            None => lines.push(labels::MAKING_THE_PREVIEW.to_string()),
        }
        Some(lines.join("\n"))
    }
}

fn labeled(
    id: &'static str,
    label: &'static str,
    kind: ButtonKind,
    cx: &Context<EditorView>,
) -> Stateful<Div> {
    button(id, label, kind, cx).debug_selector(move || id.to_string())
}

fn cancel_button(cx: &Context<EditorView>) -> Stateful<Div> {
    labeled("cancel-edits", labels::CANCEL, ButtonKind::Secondary, cx)
        .on_click(cx.listener(|view, _, window, cx| view.cancel_the_edits(window, cx)))
}

fn apply_button(id: &'static str, label: &'static str, cx: &Context<EditorView>) -> Stateful<Div> {
    labeled(id, label, ButtonKind::Primary, cx)
        .on_click(cx.listener(|view, _, window, cx| view.apply_the_edits(window, cx)))
}

fn making_the_preview(cx: &Context<EditorView>) -> Div {
    div()
        .px_4()
        .py_4()
        .text_role(TextRole::Detail, cx)
        .text_color(hsla(cx.palette().muted))
        .child(labels::MAKING_THE_PREVIEW)
}
