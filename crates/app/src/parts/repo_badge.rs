use std::collections::HashMap;

use gpui::{App, Div, Global, ParentElement, SharedString, Styled, div, px};
use tako_protocol::storage::{ListedRepo, RepoId};

use crate::theme::palette::BADGE_HUES;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BadgeSize {
    Small,
    Medium,
    Large,
}

impl BadgeSize {
    fn side(self) -> f32 {
        match self {
            BadgeSize::Small => 14.0,
            BadgeSize::Medium => 16.0,
            BadgeSize::Large => 18.0,
        }
    }

    fn radius(self) -> f32 {
        match self {
            BadgeSize::Small => 3.0,
            BadgeSize::Medium | BadgeSize::Large => 4.0,
        }
    }

    fn code_size(self) -> f32 {
        match self {
            BadgeSize::Small => 7.0,
            BadgeSize::Medium | BadgeSize::Large => 8.0,
        }
    }
}

struct RepoOfFolder(HashMap<String, RepoId>);

impl Global for RepoOfFolder {}

pub fn use_repos(repos: &[ListedRepo], cx: &mut App) {
    let by_folder = repos.iter().flat_map(|listed| {
        listed
            .folders
            .iter()
            .map(|folder| (folder.display().to_string(), listed.repo.clone()))
    });
    cx.set_global(RepoOfFolder(by_folder.collect()));
}

pub fn repo_name(repo_id: &str) -> &str {
    repo_id
        .trim_end_matches('/')
        .rsplit(['/', ':'])
        .next()
        .unwrap_or(repo_id)
}

pub fn code(repo_id: &str) -> String {
    repo_name(repo_id)
        .chars()
        .filter(|letter| letter.is_alphanumeric())
        .take(2)
        .flat_map(char::to_uppercase)
        .collect()
}

pub fn hue(repo_id: &str) -> usize {
    (fnv1a(repo_id.as_bytes()) % BADGE_HUES as u64) as usize
}

pub fn badge_hue(repo_or_folder: &str, cx: &App) -> usize {
    let repo = cx
        .try_global::<RepoOfFolder>()
        .and_then(|repos| repos.0.get(repo_or_folder));
    hue(repo.map_or(repo_or_folder, |repo| &repo.0))
}

fn fnv1a(bytes: &[u8]) -> u64 {
    const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01b3;
    bytes.iter().fold(OFFSET, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(PRIME)
    })
}

pub fn repo_badge(repo_or_folder: &str, size: BadgeSize, cx: &App) -> Div {
    let colors = cx.palette().badges[badge_hue(repo_or_folder, cx)];
    let side = size.side();
    div()
        .flex()
        .flex_none()
        .items_center()
        .justify_center()
        .size(px(side))
        .rounded(px(size.radius()))
        .bg(hsla(colors.fill))
        .text_color(hsla(colors.text))
        .text_role(TextRole::BadgeCode, cx)
        .text_size(px(size.code_size()))
        .child(code(repo_or_folder))
}

pub fn badge_chip(repo_or_folder: &str, cx: &App) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap_1p5()
        .h(px(22.))
        .px_1()
        .rounded(px(6.))
        .bg(hsla(cx.palette().fill))
        .child(repo_badge(repo_or_folder, BadgeSize::Medium, cx))
}

pub fn folder_chip(repo_or_folder: &str, branch: Option<SharedString>, cx: &App) -> Div {
    let palette = cx.palette();
    badge_chip(repo_or_folder, cx)
        .pr_2()
        .child(
            div()
                .text_role(TextRole::Detail, cx)
                .text_color(hsla(palette.label))
                .child(repo_name(repo_or_folder).to_string()),
        )
        .children(branch.map(|branch| {
            div()
                .text_role(TextRole::MonoSmall, cx)
                .text_color(hsla(palette.label))
                .child(branch)
        }))
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use gpui::TestAppContext;

    use super::*;

    const API: &str = "github.com/acme/api";

    #[gpui::test]
    fn every_folder_of_a_repo_has_the_repos_hue(cx: &mut TestAppContext) {
        let folders = ["/work/api", "/old/api", "/copies/api"];
        let listed = ListedRepo {
            repo: RepoId(API.to_string()),
            folders: folders.map(PathBuf::from).to_vec(),
        };
        cx.update(|cx| {
            use_repos(&[listed], cx);
            assert_eq!(badge_hue(API, cx), hue(API));
            for folder in folders {
                assert_eq!(badge_hue(folder, cx), hue(API));
            }
        });
    }

    #[gpui::test]
    fn a_folder_outside_a_repo_has_the_hue_of_its_path(cx: &mut TestAppContext) {
        cx.update(|cx| {
            assert_eq!(badge_hue("/work/drafts", cx), hue("/work/drafts"));
            use_repos(&[], cx);
            assert_eq!(badge_hue("/work/drafts", cx), hue("/work/drafts"));
        });
    }

    #[test]
    fn the_code_is_the_first_two_letters_of_the_name() {
        assert_eq!(code("github.com/example/sync-service"), "SY");
        assert_eq!(code("api"), "AP");
        assert_eq!(code("~/work/web/"), "WE");
    }

    #[test]
    fn a_short_name_gives_a_short_code() {
        assert_eq!(code("x"), "X");
        assert_eq!(code(""), "");
    }

    #[test]
    fn the_same_repo_always_gets_the_same_hue() {
        let first = hue("github.com/example/sync-service");
        for _ in 0..10 {
            assert_eq!(hue("github.com/example/sync-service"), first);
        }
        assert!(first < BADGE_HUES);
    }

    #[test]
    fn fnv1a_matches_the_reference_values() {
        assert_eq!(fnv1a(b""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(fnv1a(b"a"), 0xaf63_dc4c_8601_ec8c);
    }
}
