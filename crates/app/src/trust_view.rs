use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use gpui::{
    AnyElement, Context, FontWeight, Hsla, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, px,
};
use gpui_component::ActiveTheme;
use tako_protocol::trust::{DiffLine, LineChange, RepoTrust, TrustChange, TrustItem, TrustState};

use crate::repo_trust::TrustPrompts;
use crate::workspace::Workspace;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionTrust {
    Prompt(RepoTrust),
    PutOff(RepoTrust),
}

pub fn title(report: &RepoTrust) -> &'static str {
    match report.state {
        TrustState::Changed => "This repo's config changed",
        _ => "Trust this repo's config?",
    }
}

pub fn body(report: &RepoTrust) -> String {
    let name = folder_name(&report.folder);
    match report.state {
        TrustState::Changed => format!(
            "tako turned off the config in {name} until you check the changes. The code still works."
        ),
        _ => format!(
            "tako runs nothing from {name}'s config until you trust it. The code still works."
        ),
    }
}

pub fn banner_text(report: &RepoTrust) -> String {
    format!(
        "The config in {} is off until you trust it.",
        folder_name(&report.folder)
    )
}

pub fn prompt(report: &RepoTrust, cx: &Context<Workspace>) -> AnyElement {
    let theme = cx.theme();
    div()
        .id("trust-prompt")
        .debug_selector(|| "trust-prompt".to_string())
        .flex()
        .flex_col()
        .gap_3()
        .m_4()
        .p_4()
        .max_w(px(720.))
        .rounded(px(8.))
        .border_1()
        .border_color(theme.border)
        .bg(theme.secondary)
        .child(
            div()
                .text_lg()
                .font_weight(FontWeight::SEMIBOLD)
                .child(title(report)),
        )
        .child(div().text_sm().child(body(report)))
        .children(
            groups(&report.items)
                .into_iter()
                .map(|group| group_view(group, cx)),
        )
        .children(report.changes.iter().map(|change| change_view(change, cx)))
        .children(
            report
                .warnings
                .iter()
                .map(|warning| warning_line(warning, cx)),
        )
        .child(buttons(&report.folder, cx))
        .into_any_element()
}

pub fn banner(report: &RepoTrust, cx: &Context<Workspace>) -> AnyElement {
    let theme = cx.theme();
    let folder = report.folder.clone();
    div()
        .debug_selector(|| "trust-banner".to_string())
        .flex()
        .items_center()
        .justify_between()
        .gap_4()
        .px_4()
        .py_2()
        .text_sm()
        .bg(theme.secondary)
        .border_b_1()
        .border_color(theme.border)
        .child(banner_text(report))
        .child(
            button("review-button", "Review", true, cx).on_click(
                cx.listener(move |workspace, _, _, cx| workspace.review_trust(&folder, cx)),
            ),
        )
        .into_any_element()
}

pub struct ItemGroup<'a> {
    pub heading: String,
    pub items: Vec<&'a TrustItem>,
}

pub fn groups(items: &[TrustItem]) -> Vec<ItemGroup<'_>> {
    let mut by_heading: BTreeMap<Option<&str>, Vec<&TrustItem>> = BTreeMap::new();
    for item in items {
        if item.agents.is_empty() {
            by_heading.entry(None).or_default().push(item);
        }
        for agent in &item.agents {
            by_heading.entry(Some(agent)).or_default().push(item);
        }
    }
    by_heading
        .into_iter()
        .map(|(agent, items)| ItemGroup {
            heading: agent.map_or_else(
                || "What tako runs".to_string(),
                |agent| format!("What {agent} loads"),
            ),
            items,
        })
        .collect()
}

fn group_view(group: ItemGroup<'_>, cx: &Context<Workspace>) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(
            div()
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .child(group.heading),
        )
        .children(group.items.into_iter().map(|item| item_view(item, cx)))
}

fn item_view(item: &TrustItem, cx: &Context<Workspace>) -> impl IntoElement {
    let theme = cx.theme();
    div()
        .flex()
        .flex_col()
        .gap_1()
        .child(
            div()
                .font_family(theme.mono_font_family.clone())
                .font_weight(FontWeight::SEMIBOLD)
                .text_sm()
                .child(item.path.display().to_string()),
        )
        .children(
            item.lines
                .iter()
                .map(|line| code_line(line.clone(), None, cx)),
        )
        .children(
            item.warnings
                .iter()
                .map(|warning| warning_line(warning, cx)),
        )
}

fn change_view(change: &TrustChange, cx: &Context<Workspace>) -> impl IntoElement {
    let theme = cx.theme();
    div()
        .flex()
        .flex_col()
        .child(
            div()
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .child(format!("Changes in {}", change.path.display())),
        )
        .children(change.lines.iter().map(|line| diff_line(line, cx)))
        .text_color(theme.foreground)
}

fn diff_line(line: &DiffLine, cx: &Context<Workspace>) -> impl IntoElement {
    let theme = cx.theme();
    let (mark, color) = match line.change {
        LineChange::Same => (' ', None),
        LineChange::Added => ('+', Some(theme.success)),
        LineChange::Removed => ('-', Some(theme.danger)),
    };
    code_line(format!("{mark} {}", line.text), color, cx)
}

fn code_line(text: String, color: Option<Hsla>, cx: &Context<Workspace>) -> impl IntoElement {
    let theme = cx.theme();
    div()
        .font_family(theme.mono_font_family.clone())
        .text_xs()
        .text_color(color.unwrap_or(theme.muted_foreground))
        .child(text)
}

fn warning_line(warning: &str, cx: &Context<Workspace>) -> impl IntoElement {
    div()
        .text_sm()
        .text_color(cx.theme().warning)
        .child(warning.to_string())
}

fn buttons(folder: &Path, cx: &Context<Workspace>) -> impl IntoElement {
    let trusted = folder.to_path_buf();
    let put_off = folder.to_path_buf();
    div()
        .flex()
        .gap_2()
        .child(button("trust-button", "Trust", true, cx).on_click(
            cx.listener(move |workspace, _, _, cx| workspace.trust_repo(trusted.clone(), cx)),
        ))
        .child(button("not-now-button", "Not now", false, cx).on_click(
            cx.listener(move |workspace, _, _, cx| workspace.put_off_trust(&put_off, cx)),
        ))
}

fn button(
    id: &'static str,
    label: &'static str,
    is_primary: bool,
    cx: &Context<Workspace>,
) -> gpui::Stateful<gpui::Div> {
    let theme = cx.theme();
    let (background, foreground) = if is_primary {
        (theme.primary, theme.primary_foreground)
    } else {
        (theme.background, theme.foreground)
    };
    div()
        .id(id)
        .debug_selector(move || id.to_string())
        .px_3()
        .py_1()
        .rounded(px(6.))
        .cursor_pointer()
        .border_1()
        .border_color(theme.border)
        .bg(background)
        .text_color(foreground)
        .child(label)
}

fn folder_name(folder: &Path) -> String {
    folder.file_name().map_or_else(
        || folder.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

pub fn session_trust(prompts: &TrustPrompts, folders: &[PathBuf]) -> Option<SessionTrust> {
    if let Some(report) = prompts.prompt_for(folders) {
        return Some(SessionTrust::Prompt(report.clone()));
    }
    prompts
        .put_off_for(folders)
        .map(|report| SessionTrust::PutOff(report.clone()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report(state: TrustState) -> RepoTrust {
        RepoTrust {
            folder: PathBuf::from("/Users/example/repos/api"),
            repo: None,
            state,
            digest: String::new(),
            items: Vec::new(),
            changes: Vec::new(),
            warnings: Vec::new(),
        }
    }

    #[test]
    fn a_new_repo_asks_to_trust_its_config() {
        let untrusted = report(TrustState::Untrusted);
        assert_eq!(title(&untrusted), "Trust this repo's config?");
        assert_eq!(
            body(&untrusted),
            "tako runs nothing from api's config until you trust it. The code still works."
        );
    }

    fn item(path: &str, agents: &[&str]) -> TrustItem {
        TrustItem {
            path: PathBuf::from(path),
            lines: Vec::new(),
            warnings: Vec::new(),
            agents: agents.iter().map(|agent| agent.to_string()).collect(),
        }
    }

    #[test]
    fn groups_files_by_who_loads_them_with_tako_first() {
        let items = [
            item(".claude/settings.json", &["claude-code"]),
            item(".agents/mcp.json", &[]),
            item(".mcp.json", &["claude-code", "opencode"]),
        ];
        let found: Vec<(String, Vec<PathBuf>)> = groups(&items)
            .into_iter()
            .map(|group| {
                let paths = group.items.iter().map(|item| item.path.clone()).collect();
                (group.heading, paths)
            })
            .collect();
        assert_eq!(
            found,
            [
                (
                    "What tako runs".to_string(),
                    vec![PathBuf::from(".agents/mcp.json")]
                ),
                (
                    "What claude-code loads".to_string(),
                    vec![
                        PathBuf::from(".claude/settings.json"),
                        PathBuf::from(".mcp.json")
                    ]
                ),
                (
                    "What opencode loads".to_string(),
                    vec![PathBuf::from(".mcp.json")]
                ),
            ]
        );
    }

    #[test]
    fn a_changed_repo_says_its_config_is_off() {
        let changed = report(TrustState::Changed);
        assert_eq!(title(&changed), "This repo's config changed");
        assert!(body(&changed).contains("until you check the changes"));
    }
}
