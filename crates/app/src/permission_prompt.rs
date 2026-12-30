use std::path::Path;

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, AppContext, Div, Entity, FocusHandle, InteractiveElement, IntoElement,
    ParentElement, Pixels, ScrollHandle, SharedString, Stateful, StatefulInteractiveElement,
    Styled, WeakEntity, Window, div, px,
};
use gpui_component::Sizable;
use gpui_component::input::{Input, InputState};
use serde_json::Value;
use tako_protocol::agent::PermissionMode;
use tako_protocol::permission::{PermissionAsked, PermissionId};
use tako_protocol::repo_or_folder::RepoOrFolder;
use tako_protocol::rule::RuleScope;

use crate::labels;
use crate::labels::scratch::SCRATCH_FOLDER;
use crate::parts::button::{ButtonKind, button};
use crate::parts::hidden_characters::hidden_characters_note;
use crate::parts::repo_badge::is_scratch;
use crate::parts::scroll_bar::scroll_bar;
use crate::session_view::SessionView;
use crate::theme::off_field::off_field;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

pub mod subject_box;

use subject_box::{SCROLL_BAR_WIDTH, SubjectBox, TALLEST};

const ALLOW_ONCE: &str = "allow_once";
const REJECT_ONCE: &str = "reject_once";
const REJECT_ALWAYS: &str = "reject_always";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choices {
    pub allow_once: Option<String>,
    pub deny: Option<String>,
}

impl Choices {
    pub fn of(options: &Value) -> Choices {
        let option_of_kind = |kind: &str| {
            options
                .as_array()?
                .iter()
                .find(|option| option.get("kind").and_then(Value::as_str) == Some(kind))?
                .get("optionId")?
                .as_str()
                .map(str::to_string)
        };
        Choices {
            allow_once: option_of_kind(ALLOW_ONCE),
            deny: option_of_kind(REJECT_ONCE).or_else(|| option_of_kind(REJECT_ALWAYS)),
        }
    }
}

pub struct RuleEditor {
    pub fields: Vec<RuleField>,
    pub scope: RuleScope,
    pub saving: bool,
    pub scroll: ScrollHandle,
}

pub struct RuleField {
    pub input: Entity<InputState>,
    pub error: Option<String>,
    pub added: bool,
}

impl RuleEditor {
    pub fn open(suggested: &[String], window: &mut Window, cx: &mut App) -> RuleEditor {
        let rules = if suggested.is_empty() {
            vec![String::new()]
        } else {
            suggested.to_vec()
        };
        let fields = rules
            .into_iter()
            .map(|rule| RuleField {
                input: cx.new(|cx| InputState::new(window, cx).default_value(rule)),
                error: None,
                added: false,
            })
            .collect();
        RuleEditor {
            fields,
            scope: RuleScope::Global,
            saving: false,
            scroll: ScrollHandle::new(),
        }
    }

    pub fn show_error(&mut self, index: usize, error: String) {
        if let Some(field) = self.fields.get_mut(index) {
            field.error = Some(error);
            self.scroll.scroll_to_item(index);
        }
    }
}

pub fn prompt_id(permission: &PermissionId) -> String {
    format!("prompt-{permission}")
}

pub fn title_id(permission: &PermissionId) -> String {
    format!("prompt-title-{permission}")
}

pub fn subject_box_id(permission: &PermissionId) -> String {
    format!("prompt-box-{permission}")
}

pub fn scroll_note_id(permission: &PermissionId) -> String {
    format!("prompt-scroll-note-{permission}")
}

pub fn allow_once_id(permission: &PermissionId) -> String {
    format!("allow-once-{permission}")
}

pub fn always_allow_id(permission: &PermissionId) -> String {
    format!("always-allow-{permission}")
}

pub fn deny_id(permission: &PermissionId) -> String {
    format!("deny-{permission}")
}

pub fn rule_fields_id(permission: &PermissionId) -> String {
    format!("rule-fields-{permission}")
}

pub fn rule_field_id(permission: &PermissionId, index: usize) -> String {
    format!("rule-field-{permission}-{index}")
}

pub fn rule_error_id(permission: &PermissionId, index: usize) -> String {
    format!("rule-error-{permission}-{index}")
}

pub fn hidden_characters_id(permission: &PermissionId, index: usize) -> String {
    format!("rule-hidden-characters-{permission}-{index}")
}

pub fn scope_id(permission: &PermissionId, scope: RuleScope) -> String {
    match scope {
        RuleScope::Repo => format!("scope-repo-{permission}"),
        _ => format!("scope-global-{permission}"),
    }
}

pub fn add_and_allow_id(permission: &PermissionId) -> String {
    format!("add-and-allow-{permission}")
}

pub fn cancel_rules_id(permission: &PermissionId) -> String {
    format!("cancel-rules-{permission}")
}

pub struct PromptState {
    pub subject_box: SubjectBox,
    pub first_answer: FocusHandle,
}

impl PromptState {
    pub fn new(cx: &App) -> PromptState {
        PromptState {
            subject_box: SubjectBox::new(cx),
            first_answer: cx.focus_handle().tab_index(0).tab_stop(true),
        }
    }
}

pub struct Prompt<'a> {
    pub asked: &'a PermissionAsked,
    pub own: RepoOrFolder,
    pub agent: &'a str,
    pub worktree: &'a Path,
    pub mode: Option<PermissionMode>,
    pub answering: bool,
    pub editor: Option<&'a RuleEditor>,
    pub state: &'a PromptState,
}

const LABEL_WIDTH: f32 = 54.;
const RULES_WITH_NO_SCROLL_BAR: usize = 4;
const SHORTEST_RULES: Pixels = px(30.);
const BESIDE_THE_SCROLL_BAR: Pixels = px(14.);

pub fn render(prompt: Prompt, view: WeakEntity<SessionView>, cx: &App) -> AnyElement {
    let asked = prompt.asked;
    let palette = cx.palette();
    let question =
        labels::prompt_question(&asked.arm, prompt.agent, &asked.tool_call, prompt.worktree);
    let selector = prompt_id(&asked.permission);
    let subject_box = &prompt.state.subject_box;
    let drawn = subject_box.drawn();
    let scroll_note = drawn
        .scrolls
        .then(|| labels::scroll_to_see_all(question.counts, drawn.lines));
    let subject = question.subject.map(|subject| {
        subject_box::render(&asked.permission, subject, subject_box, view.clone(), cx)
    });
    let body = match prompt.editor {
        Some(editor) => rule_editor(editor, asked, prompt.own, view, cx).into_any_element(),
        None => answers(&prompt, scroll_note, view, cx).into_any_element(),
    };
    div()
        .debug_selector(move || selector)
        .flex()
        .flex_col()
        .min_h_0()
        .gap(px(10.))
        .pt(px(12.))
        .pb(px(14.))
        .px(px(14.))
        .border_b_1()
        .border_color(hsla(palette.border))
        .child(head(&asked.permission, question.title, prompt.mode, cx))
        .children(subject)
        .child(body)
        .into_any_element()
}

fn head(
    permission: &PermissionId,
    title: String,
    mode: Option<PermissionMode>,
    cx: &App,
) -> impl IntoElement {
    let palette = cx.palette();
    let title_selector = title_id(permission);
    div()
        .flex()
        .items_center()
        .gap_2()
        .child(
            div()
                .flex_none()
                .size(px(7.))
                .rounded_full()
                .bg(hsla(palette.soon)),
        )
        .child(
            div()
                .debug_selector(move || title_selector)
                .flex_1()
                .min_w_0()
                .truncate()
                .text_role(TextRole::Label, cx)
                .text_color(hsla(palette.text))
                .child(title),
        )
        .children(mode.map(|mode| {
            div()
                .flex_none()
                .text_role(TextRole::Small, cx)
                .text_color(hsla(palette.muted))
                .child(labels::prompt_mode(mode))
        }))
}

fn note(text: impl Into<SharedString>, cx: &App) -> impl IntoElement {
    div()
        .text_role(TextRole::Detail, cx)
        .text_color(hsla(cx.palette().muted))
        .child(text.into())
}

fn answers(
    prompt: &Prompt,
    scroll_note: Option<String>,
    view: WeakEntity<SessionView>,
    cx: &App,
) -> impl IntoElement {
    let asked = prompt.asked;
    let waits = labels::prompt_waits(&asked.arm);
    let note_line = match scroll_note {
        Some(scroll_note) => {
            let selector = scroll_note_id(&asked.permission);
            div()
                .debug_selector(move || selector)
                .child(note(format!("{scroll_note} {waits}"), cx))
        }
        None => div().child(note(waits, cx)),
    };
    let choices = Choices::of(&asked.options);
    let no_one_time_yes = choices
        .allow_once
        .is_none()
        .then(|| labels::no_one_time_yes(prompt.agent));
    let free = !prompt.answering;
    let permission = &asked.permission;
    let answer = |option: Option<String>| {
        let view = view.clone();
        let permission = permission.clone();
        option.filter(|_| free).map(|option| {
            move |window: &mut Window, cx: &mut App| {
                view.update(cx, |view, cx| {
                    view.answer(permission.clone(), option.clone(), cx);
                    view.go_on_typing_after_a_key(window, cx);
                })
                .ok();
            }
        })
    };
    let allow_once_is_first = choices.allow_once.is_some();
    let first_answer = &prompt.state.first_answer;
    let always_allow = (free && choices.allow_once.is_some()).then(|| {
        let view = view.clone();
        let permission = permission.clone();
        move |window: &mut Window, cx: &mut App| {
            view.update(cx, |view, cx| {
                view.open_rule_editor(permission.clone(), window, cx)
            })
            .ok();
        }
    });
    div()
        .flex()
        .flex_col()
        .flex_none()
        .gap(px(10.))
        .child(note_line)
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(
                    answer_button(
                        allow_once_id(permission),
                        labels::ALLOW_ONCE,
                        ButtonKind::Primary,
                        answer(choices.allow_once.clone()),
                        cx,
                    )
                    .when(allow_once_is_first && free, |button| {
                        button.track_focus(first_answer)
                    }),
                )
                .child(answer_button(
                    always_allow_id(permission),
                    labels::ALWAYS_ALLOW,
                    ButtonKind::Secondary,
                    always_allow,
                    cx,
                ))
                .child(
                    answer_button(
                        deny_id(permission),
                        labels::DENY,
                        ButtonKind::Secondary,
                        answer(choices.deny.clone()),
                        cx,
                    )
                    .when(!allow_once_is_first && free, |button| {
                        button.track_focus(first_answer)
                    }),
                )
                .children(no_one_time_yes.map(|reason| note(reason, cx))),
        )
}

fn rule_editor(
    editor: &RuleEditor,
    asked: &PermissionAsked,
    own: RepoOrFolder,
    view: WeakEntity<SessionView>,
    cx: &App,
) -> impl IntoElement {
    let permission = &asked.permission;
    let free = !editor.saving;
    let save = free.then(|| {
        let view = view.clone();
        let permission = permission.clone();
        move |_: &mut Window, cx: &mut App| {
            view.update(cx, |view, cx| view.add_rules(permission.clone(), cx))
                .ok();
        }
    });
    let cancel = free.then(|| {
        let view = view.clone();
        let permission = permission.clone();
        move |_: &mut Window, cx: &mut App| {
            view.update(cx, |view, cx| view.close_rule_editor(&permission, cx))
                .ok();
        }
    });
    div()
        .flex()
        .flex_col()
        .min_h_0()
        .gap(px(10.))
        .child(div().flex_none().child(note(labels::ALWAYS_ALLOW_NOTE, cx)))
        .child(rule_fields(editor, permission, cx))
        .child(labeled_row(
            Some(labels::SAVE_IN_HEADING),
            save_in(editor, asked, own, view, cx),
            cx,
        ))
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .gap_2()
                .child(answer_button(
                    add_and_allow_id(permission),
                    labels::ADD_AND_ALLOW,
                    ButtonKind::Primary,
                    save,
                    cx,
                ))
                .child(answer_button(
                    cancel_rules_id(permission),
                    labels::CANCEL,
                    ButtonKind::Secondary,
                    cancel,
                    cx,
                )),
        )
}

fn rule_fields(editor: &RuleEditor, permission: &PermissionId, cx: &App) -> impl IntoElement {
    let id = rule_fields_id(permission);
    let selector = id.clone();
    let scroll_bar_id = format!("{id}-scroll-bar");
    let rows = editor.fields.iter().enumerate().map(|(index, field)| {
        let heading = (index == 0).then_some(labels::RULE_HEADING);
        let field = rule_field(permission, index, field, !editor.saving, cx);
        labeled_row(heading, field, cx)
    });
    div()
        .debug_selector(move || selector)
        .relative()
        .flex()
        .flex_col()
        .min_h(SHORTEST_RULES)
        .max_h(TALLEST)
        .child(
            div()
                .id(id)
                .flex()
                .flex_col()
                .min_h_0()
                .gap(px(10.))
                .when(editor.fields.len() > RULES_WITH_NO_SCROLL_BAR, |rows| {
                    rows.pr(BESIDE_THE_SCROLL_BAR)
                })
                .overflow_y_scroll()
                .track_scroll(&editor.scroll)
                .children(rows),
        )
        .child(scroll_bar(
            scroll_bar_id,
            &editor.scroll,
            SCROLL_BAR_WIDTH,
            cx,
        ))
}

fn labeled_row(heading: Option<&'static str>, content: impl IntoElement, cx: &App) -> Div {
    div()
        .flex()
        .flex_none()
        .items_start()
        .gap_2()
        .child(
            div()
                .flex_none()
                .w(px(LABEL_WIDTH))
                .pt(px(7.))
                .text_role(TextRole::Button, cx)
                .text_color(hsla(cx.palette().text))
                .children(heading),
        )
        .child(div().flex_1().min_w_0().child(content))
}

fn save_in(
    editor: &RuleEditor,
    asked: &PermissionAsked,
    own: RepoOrFolder,
    view: WeakEntity<SessionView>,
    cx: &App,
) -> impl IntoElement {
    let permission = &asked.permission;
    let free = !editor.saving;
    let repo_folder = asked.repo_folder.as_ref();
    let repo = repo_folder.map(|folder| {
        if is_scratch(&folder.display().to_string(), cx) {
            SCRATCH_FOLDER.to_string()
        } else {
            labels::repo_scope(folder, own)
        }
    });
    let options = std::iter::once((RuleScope::Global, labels::GLOBAL_SCOPE.to_string()))
        .chain(repo.map(|label| (RuleScope::Repo, label)));
    let segment = |(scope, label): (RuleScope, String)| {
        let view = view.clone();
        let picked = permission.clone();
        let pick = free.then_some(move |_: &mut Window, cx: &mut App| {
            view.update(cx, |view, cx| view.pick_rule_scope(&picked, scope, cx))
                .ok();
        });
        segment(
            scope_id(permission, scope),
            label,
            editor.scope == scope,
            pick,
            cx,
        )
    };
    let palette = cx.palette();
    div()
        .flex()
        .items_center()
        .gap(px(10.))
        .child(
            div()
                .flex()
                .flex_none()
                .items_center()
                .p(px(2.))
                .rounded(px(6.))
                .bg(hsla(palette.fill))
                .children(options.map(segment)),
        )
        .child(note(labels::scope_hint(editor.scope, own), cx))
}

fn segment(
    id: String,
    label: String,
    picked: bool,
    on_click: Option<impl Fn(&mut Window, &mut App) + 'static>,
    cx: &App,
) -> impl IntoElement {
    let palette = cx.palette();
    let selector = id.clone();
    let segment = div()
        .id(SharedString::from(id))
        .debug_selector(move || selector)
        .px(px(10.))
        .py(px(4.))
        .rounded(px(5.))
        .border_1()
        .child(label);
    let segment = if picked {
        segment
            .bg(hsla(palette.background))
            .border_color(hsla(palette.border))
            .text_role(TextRole::Button, cx)
            .text_color(hsla(palette.text))
    } else {
        segment
            .border_color(hsla(palette.fill))
            .text_role(TextRole::Detail, cx)
            .text_color(hsla(palette.label))
    };
    match on_click {
        Some(on_click) => segment
            .cursor_pointer()
            .on_click(move |_, window, cx| on_click(window, cx)),
        None => segment,
    }
}

fn rule_field(
    permission: &PermissionId,
    index: usize,
    field: &RuleField,
    free: bool,
    cx: &App,
) -> impl IntoElement {
    let selector = rule_field_id(permission, index);
    let error_selector = rule_error_id(permission, index);
    let hidden = hidden_characters_note(
        hidden_characters_id(permission, index),
        labels::hidden_characters_in(labels::RULE, &field.input.read(cx).value()),
        cx,
    );
    let is_off = field.added || !free;
    let input = Input::new(&field.input).small().disabled(is_off);
    div()
        .flex()
        .flex_col()
        .gap_1()
        .child(
            div()
                .debug_selector(move || selector)
                .text_role(TextRole::Mono, cx)
                .child(off_field(input, is_off, cx)),
        )
        .children(hidden)
        .children(field.error.clone().map(|error| {
            div()
                .debug_selector(move || error_selector)
                .text_role(TextRole::Detail, cx)
                .text_color(hsla(cx.palette().error))
                .child(error)
        }))
}

fn answer_button(
    id: String,
    label: &'static str,
    kind: ButtonKind,
    on_click: Option<impl Fn(&mut Window, &mut App) + 'static>,
    cx: &App,
) -> Stateful<Div> {
    let selector = id.clone();
    let Some(on_click) = on_click else {
        return button(id, label, ButtonKind::Disabled, cx).debug_selector(move || selector);
    };
    button(id, label, kind, cx)
        .debug_selector(move || selector)
        .on_click(move |_, window, cx| on_click(window, cx))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn option(id: &str, kind: &str) -> Value {
        json!({"optionId": id, "name": id, "kind": kind})
    }

    #[test]
    fn allow_once_and_deny_pick_the_agents_one_time_options() {
        let options = json!([
            option("allow-always", "allow_always"),
            option("allow", "allow_once"),
            option("reject", "reject_once"),
            option("reject-always", "reject_always"),
        ]);
        assert_eq!(
            Choices::of(&options),
            Choices {
                allow_once: Some("allow".to_string()),
                deny: Some("reject".to_string()),
            }
        );
    }

    #[test]
    fn deny_falls_back_to_reject_always() {
        let options = json!([option("reject-always", "reject_always")]);
        assert_eq!(
            Choices::of(&options),
            Choices {
                allow_once: None,
                deny: Some("reject-always".to_string()),
            }
        );
    }

    #[test]
    fn options_that_arent_a_list_offer_nothing() {
        assert_eq!(
            Choices::of(&json!({})),
            Choices {
                allow_once: None,
                deny: None,
            }
        );
    }
}
