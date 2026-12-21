use std::path::Path;

use gpui::{
    AnyElement, App, AppContext, Entity, InteractiveElement, IntoElement, ParentElement,
    SharedString, StatefulInteractiveElement, Styled, WeakEntity, Window, div, px,
};
use gpui_component::ActiveTheme;
use gpui_component::input::{Input, InputState};
use serde_json::Value;
use tako_protocol::permission::{PermissionAsked, PermissionId};
use tako_protocol::rule::RuleScope;

use crate::labels;
use crate::session_view::SessionView;
use crate::theme::type_scale::{TextRole, TextRoleExt};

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
        }
    }
}

pub fn prompt_id(permission: &PermissionId) -> String {
    format!("prompt-{permission}")
}

pub fn title_id(permission: &PermissionId) -> String {
    format!("prompt-title-{permission}")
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

pub fn rule_field_id(permission: &PermissionId, index: usize) -> String {
    format!("rule-field-{permission}-{index}")
}

pub fn rule_error_id(permission: &PermissionId, index: usize) -> String {
    format!("rule-error-{permission}-{index}")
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

pub struct Prompt<'a> {
    pub asked: &'a PermissionAsked,
    pub agent: &'a str,
    pub worktree: &'a Path,
    pub answering: bool,
    pub editor: Option<&'a RuleEditor>,
}

pub fn render(prompt: Prompt, view: WeakEntity<SessionView>, cx: &App) -> AnyElement {
    let asked = prompt.asked;
    let theme = cx.theme();
    let choices = Choices::of(&asked.options);
    let title = labels::prompt_title(&asked.arm, prompt.agent, &asked.tool_call, prompt.worktree);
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
            move |_: &mut Window, cx: &mut App| {
                view.update(cx, |view, cx| {
                    view.answer(permission.clone(), option.clone(), cx)
                })
                .ok();
            }
        })
    };
    let always_allow =
        (free && prompt.editor.is_none() && choices.allow_once.is_some()).then(|| {
            let view = view.clone();
            let permission = permission.clone();
            move |window: &mut Window, cx: &mut App| {
                view.update(cx, |view, cx| {
                    view.open_rule_editor(permission.clone(), window, cx)
                })
                .ok();
            }
        });
    let selector = prompt_id(permission);
    let title_selector = title_id(permission);
    div()
        .debug_selector(move || selector)
        .flex()
        .flex_col()
        .gap_2()
        .px_3()
        .py_2()
        .rounded(px(6.))
        .border_1()
        .border_color(theme.warning)
        .text_role(TextRole::Body, cx)
        .child(div().debug_selector(move || title_selector).child(title))
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(button(
                    allow_once_id(permission),
                    labels::ALLOW_ONCE,
                    true,
                    answer(choices.allow_once.clone()),
                    cx,
                ))
                .child(button(
                    always_allow_id(permission),
                    labels::ALWAYS_ALLOW,
                    false,
                    always_allow,
                    cx,
                ))
                .child(button(
                    deny_id(permission),
                    labels::DENY,
                    false,
                    answer(choices.deny.clone()),
                    cx,
                ))
                .children(no_one_time_yes.map(|reason| {
                    div()
                        .text_role(TextRole::Detail, cx)
                        .text_color(theme.muted_foreground)
                        .child(reason)
                })),
        )
        .children(
            prompt
                .editor
                .map(|editor| rule_editor(editor, asked, view, cx)),
        )
        .into_any_element()
}

fn rule_editor(
    editor: &RuleEditor,
    asked: &PermissionAsked,
    view: WeakEntity<SessionView>,
    cx: &App,
) -> impl IntoElement {
    let permission = &asked.permission;
    let free = !editor.saving;
    let scopes = std::iter::once(RuleScope::Global)
        .chain(asked.repo_folder.is_some().then_some(RuleScope::Repo));
    let scope_button = |scope: RuleScope| {
        let view = view.clone();
        let picked = permission.clone();
        let pick = free.then_some(move |_: &mut Window, cx: &mut App| {
            view.update(cx, |view, cx| view.pick_rule_scope(&picked, scope, cx))
                .ok();
        });
        let label = match scope {
            RuleScope::Repo => labels::REPO_SCOPE,
            _ => labels::GLOBAL_SCOPE,
        };
        button(
            scope_id(permission, scope),
            label,
            editor.scope == scope,
            pick,
            cx,
        )
    };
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
        .gap_2()
        .pt_2()
        .border_t_1()
        .border_color(cx.theme().border)
        .children(
            editor
                .fields
                .iter()
                .enumerate()
                .map(|(index, field)| rule_field(permission, index, field, free, cx)),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .children(scopes.map(scope_button)),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(button(
                    add_and_allow_id(permission),
                    labels::ADD_AND_ALLOW,
                    true,
                    save,
                    cx,
                ))
                .child(button(
                    cancel_rules_id(permission),
                    labels::CANCEL,
                    false,
                    cancel,
                    cx,
                )),
        )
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
    div()
        .flex()
        .flex_col()
        .gap_1()
        .child(
            div()
                .debug_selector(move || selector)
                .child(Input::new(&field.input).disabled(field.added || !free)),
        )
        .children(field.error.clone().map(|error| {
            div()
                .debug_selector(move || error_selector)
                .text_role(TextRole::Detail, cx)
                .text_color(cx.theme().danger)
                .child(error)
        }))
}

fn button(
    id: String,
    label: &'static str,
    primary: bool,
    on_click: Option<impl Fn(&mut Window, &mut App) + 'static>,
    cx: &App,
) -> impl IntoElement {
    let theme = cx.theme();
    let selector = id.clone();
    let button = div()
        .id(SharedString::from(id))
        .debug_selector(move || selector)
        .px_3()
        .py_1()
        .rounded(px(6.))
        .text_role(TextRole::Body, cx)
        .child(label);
    let Some(on_click) = on_click else {
        return button.bg(theme.muted).text_color(theme.muted_foreground);
    };
    let button = if primary {
        button
            .bg(theme.primary)
            .text_color(theme.primary_foreground)
    } else {
        button.border_1().border_color(theme.border)
    };
    button
        .cursor_pointer()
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
