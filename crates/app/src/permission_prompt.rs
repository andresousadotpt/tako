use std::path::Path;

use gpui::{
    AnyElement, App, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, WeakEntity, div, px,
};
use gpui_component::ActiveTheme;
use serde_json::Value;
use tako_protocol::permission::{PermissionAsked, PermissionId};

use crate::labels;
use crate::session_view::SessionView;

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

pub fn prompt_id(permission: &PermissionId) -> String {
    format!("prompt-{permission}")
}

pub fn title_id(permission: &PermissionId) -> String {
    format!("prompt-title-{permission}")
}

pub fn allow_once_id(permission: &PermissionId) -> String {
    format!("allow-once-{permission}")
}

pub fn deny_id(permission: &PermissionId) -> String {
    format!("deny-{permission}")
}

pub struct Prompt<'a> {
    pub asked: &'a PermissionAsked,
    pub agent: &'a str,
    pub worktree: &'a Path,
    pub answering: bool,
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
    let button = |id: String, label: &'static str, option: Option<String>, primary: bool| {
        let option = option.filter(|_| !prompt.answering);
        answer_button(
            id,
            label,
            option,
            primary,
            &asked.permission,
            view.clone(),
            cx,
        )
    };
    let selector = prompt_id(&asked.permission);
    let title_selector = title_id(&asked.permission);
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
        .text_sm()
        .child(div().debug_selector(move || title_selector).child(title))
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(button(
                    allow_once_id(&asked.permission),
                    labels::ALLOW_ONCE,
                    choices.allow_once.clone(),
                    true,
                ))
                .child(button(
                    deny_id(&asked.permission),
                    labels::DENY,
                    choices.deny.clone(),
                    false,
                ))
                .children(no_one_time_yes.map(|reason| {
                    div()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(reason)
                })),
        )
        .into_any_element()
}

fn answer_button(
    id: String,
    label: &'static str,
    option: Option<String>,
    primary: bool,
    permission: &PermissionId,
    view: WeakEntity<SessionView>,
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
        .text_sm()
        .child(label);
    let Some(option) = option else {
        return button.bg(theme.muted).text_color(theme.muted_foreground);
    };
    let permission = permission.clone();
    let button = if primary {
        button
            .bg(theme.primary)
            .text_color(theme.primary_foreground)
    } else {
        button.border_1().border_color(theme.border)
    };
    button.cursor_pointer().on_click(move |_, _, cx| {
        view.update(cx, |view, cx| {
            view.answer(permission.clone(), option.clone(), cx)
        })
        .ok();
    })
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
