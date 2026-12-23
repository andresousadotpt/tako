use std::path::{Path, PathBuf};

use gpui::prelude::FluentBuilder;
use gpui::{
    Anchor, App, Div, InteractiveElement, IntoElement, ParentElement, RenderOnce, SharedString,
    Stateful, StatefulInteractiveElement, Styled, Window, div, px,
};
use gpui_component::Selectable;
use gpui_component::popover::Popover;

use super::fit::FolderForm;
use crate::labels;
use crate::parts::hover_text::hover_text;
use crate::parts::raised::raised;
use crate::parts::repo_badge::{BadgeSize, badge_chip, folder_chip, repo_badge};
use crate::sessions::folder_name;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

pub const MORE_FOLDERS_ID: &str = "more-folders";
pub const FOLDERS_MENU_ID: &str = "folders-that-dont-fit";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BarFolder {
    pub path: PathBuf,
    pub branch: Option<String>,
}

impl BarFolder {
    pub fn name(&self) -> String {
        folder_name(&self.path)
    }

    pub fn shown_branch(&self) -> Option<SharedString> {
        self.branch
            .as_deref()
            .map(|branch| labels::branch(branch).into())
    }

    fn in_full(&self) -> String {
        match self.shown_branch() {
            Some(branch) => format!("{}  {branch}", self.name()),
            None => self.name(),
        }
    }

    fn shows_everything_in(&self, form: FolderForm) -> bool {
        match form {
            FolderForm::WithBranch => true,
            FolderForm::WithName => self.branch.is_none(),
            FolderForm::Badge => false,
        }
    }
}

pub fn folder_badge_id(folder: &Path) -> String {
    format!("folder-{}", folder_name(folder))
}

pub fn folder_badge(folder: &BarFolder, form: FolderForm, cx: &App) -> Stateful<Div> {
    let path = folder.path.display().to_string();
    let chip = match form {
        FolderForm::WithBranch => folder_chip(&path, folder.shown_branch(), cx),
        FolderForm::WithName => folder_chip(&path, None, cx),
        FolderForm::Badge => badge_chip(&path, cx),
    };
    let selector = folder_badge_id(&folder.path);
    chip.id(SharedString::from(path))
        .debug_selector(move || selector)
        .when(!folder.shows_everything_in(form), |chip| {
            chip.tooltip(hover_text(folder.in_full()))
        })
}

pub fn more_folders(hidden: &[BarFolder]) -> impl IntoElement {
    let names: Vec<String> = hidden.iter().map(BarFolder::name).collect();
    let hidden = hidden.to_vec();
    Popover::new("more-folders-menu")
        .anchor(Anchor::TopLeft)
        .appearance(false)
        .offset(px(5.))
        .trigger(MoreFolders {
            label: labels::more_folders(names.len()).into(),
            names: names.join(", ").into(),
            is_open: false,
        })
        .content(move |_, _, cx| {
            raised(10., cx)
                .id(FOLDERS_MENU_ID)
                .debug_selector(|| FOLDERS_MENU_ID.to_string())
                .occlude()
                .flex_col()
                .w(px(250.))
                .max_h(px(400.))
                .overflow_y_scroll()
                .p(px(6.))
                .children(hidden.iter().map(|folder| folder_row(folder, cx)))
        })
}

fn folder_row(folder: &BarFolder, cx: &App) -> Div {
    let palette = cx.palette();
    let selector = format!("hidden-{}", folder_badge_id(&folder.path));
    div()
        .debug_selector(move || selector)
        .flex()
        .flex_none()
        .items_center()
        .gap(px(10.))
        .h(px(32.))
        .px_2()
        .child(repo_badge(
            &folder.path.display().to_string(),
            BadgeSize::Medium,
            cx,
        ))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_role(TextRole::Body, cx)
                .text_color(hsla(palette.text))
                .child(folder.name()),
        )
        .children(folder.shown_branch().map(|branch| {
            div()
                .max_w(px(120.))
                .truncate()
                .text_role(TextRole::MonoSmall, cx)
                .text_color(hsla(palette.muted))
                .child(branch)
        }))
}

#[derive(IntoElement)]
struct MoreFolders {
    label: SharedString,
    names: SharedString,
    is_open: bool,
}

impl Selectable for MoreFolders {
    fn selected(mut self, selected: bool) -> Self {
        self.is_open = selected;
        self
    }

    fn is_selected(&self) -> bool {
        self.is_open
    }
}

impl RenderOnce for MoreFolders {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let palette = cx.palette();
        let hover = hsla(palette.nav_highlight);
        div()
            .id(MORE_FOLDERS_ID)
            .debug_selector(|| MORE_FOLDERS_ID.to_string())
            .flex()
            .flex_none()
            .items_center()
            .h(px(22.))
            .px(px(6.))
            .rounded(px(6.))
            .bg(hsla(palette.fill))
            .text_role(TextRole::Detail, cx)
            .text_color(hsla(palette.label))
            .cursor_pointer()
            .hover(move |style| style.bg(hover))
            .child(self.label)
            .when(!self.is_open, |chip| chip.tooltip(hover_text(self.names)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn web(branch: Option<&str>) -> BarFolder {
        BarFolder {
            path: PathBuf::from("/work/web"),
            branch: branch.map(str::to_string),
        }
    }

    #[test]
    fn a_badge_reads_in_full_with_its_branch() {
        assert_eq!(web(Some("tako/retry")).in_full(), "web  ⎇ tako/retry");
        assert_eq!(web(None).in_full(), "web");
    }

    #[test]
    fn a_badge_that_shows_everything_needs_no_hover_text() {
        let with_branch = web(Some("tako/retry"));
        assert!(with_branch.shows_everything_in(FolderForm::WithBranch));
        assert!(!with_branch.shows_everything_in(FolderForm::WithName));
        assert!(web(None).shows_everything_in(FolderForm::WithName));
        assert!(!web(None).shows_everything_in(FolderForm::Badge));
    }
}
