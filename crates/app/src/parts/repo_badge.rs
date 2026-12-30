use std::collections::{HashMap, HashSet};
use std::path::Path;

use gpui::{App, Div, Global, ParentElement, SharedString, Styled, div, px};
use tako_protocol::session::{SessionInfo, SessionRepo};
use tako_protocol::storage::{ListedRepo, RepoId};
use tako_protocol::types::SessionSummary;
use tako_terminal::visible;

use crate::labels::scratch::THE_SCRATCH_FOLDER;
use crate::theme::palette::BADGE_HUES;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BadgeSize {
    Small,
    Medium,
    Large,
    ExtraLarge,
    Largest,
}

impl BadgeSize {
    pub const fn side(self) -> f32 {
        match self {
            BadgeSize::Small => 14.0,
            BadgeSize::Medium => 16.0,
            BadgeSize::Large => 18.0,
            BadgeSize::ExtraLarge => 28.0,
            BadgeSize::Largest => 36.0,
        }
    }

    fn radius(self) -> f32 {
        match self {
            BadgeSize::Small => 3.0,
            BadgeSize::Medium | BadgeSize::Large => 4.0,
            BadgeSize::ExtraLarge => 6.0,
            BadgeSize::Largest => 8.0,
        }
    }

    fn code_size(self) -> f32 {
        match self {
            BadgeSize::Small => 7.0,
            BadgeSize::Medium | BadgeSize::Large => 8.0,
            BadgeSize::ExtraLarge => 11.0,
            BadgeSize::Largest => 13.0,
        }
    }
}

#[derive(Default)]
struct KnownRepos {
    of_folder: HashMap<String, RepoId>,
    newest_folder: HashMap<RepoId, String>,
    folder_in_a_session: HashMap<RepoId, String>,
    scratch: HashSet<String>,
}

impl Global for KnownRepos {}

pub fn use_repos(repos: &[ListedRepo], cx: &mut App) {
    let of_folder = repos.iter().flat_map(|listed| {
        listed
            .folders
            .iter()
            .map(|folder| (shown(folder), listed.repo.clone()))
    });
    let newest_folder = repos.iter().filter_map(|listed| {
        let folder = listed.folders.first()?;
        Some((listed.repo.clone(), shown(folder)))
    });
    let known = cx.default_global::<KnownRepos>();
    known.of_folder = of_folder.collect();
    known.newest_folder = newest_folder.collect();
}

pub fn use_repos_of_a_session(info: &SessionInfo, cx: &mut App) {
    let in_scratch = |entry: &&SessionRepo| info.is_scratch(&entry.folder);
    let scratch_repos = info.repos.iter().filter(in_scratch);
    let scratch = scratch_repos
        .map(|entry| entry.repo.0.clone())
        .chain(info.scratch.as_deref().map(shown));
    let folders = info
        .repos
        .iter()
        .map(|entry| (entry.repo.clone(), shown(&entry.folder)));
    let known = cx.default_global::<KnownRepos>();
    known.folder_in_a_session.extend(folders);
    known.scratch.extend(scratch);
}

pub fn use_scratch_folders(sessions: &[SessionSummary], cx: &mut App) {
    let scratch = sessions
        .iter()
        .filter_map(|summary| summary.scratch.as_deref().map(shown));
    let known = cx.default_global::<KnownRepos>();
    known.scratch.extend(scratch);
}

pub fn is_scratch(repo_or_folder: &str, cx: &App) -> bool {
    cx.try_global::<KnownRepos>()
        .is_some_and(|known| known.scratch.contains(repo_or_folder))
}

impl KnownRepos {
    fn folder_of(&self, repo: &RepoId) -> Option<&str> {
        let folder = self.newest_folder.get(repo);
        folder
            .or_else(|| self.folder_in_a_session.get(repo))
            .map(String::as_str)
    }

    fn repo_now(&self, repo_or_folder: &str) -> Option<&RepoId> {
        let repo = RepoId(repo_or_folder.to_string());
        let folder = if self.newest_folder.contains_key(&repo) {
            None
        } else {
            self.folder_in_a_session.get(&repo)
        };
        self.of_folder
            .get(folder.map_or(repo_or_folder, String::as_str))
    }
}

fn shown(folder: &Path) -> String {
    folder.display().to_string()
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

pub fn badge_code(repo_or_folder: &str, cx: &App) -> String {
    let repo = RepoId(repo_or_folder.to_string());
    code(folder_with_no_name(&repo, cx).unwrap_or(repo_or_folder))
}

pub fn name_of_folder(folder: &Path, cx: &App) -> String {
    let shown = folder.display().to_string();
    let known = cx.try_global::<KnownRepos>();
    match known.and_then(|known| known.repo_now(&shown)) {
        Some(repo) => name_of_repo(repo, cx),
        None => visible(repo_name(&shown)),
    }
}

pub fn name_of_repo(repo: &RepoId, cx: &App) -> String {
    if is_scratch(&repo.0, cx) {
        return THE_SCRATCH_FOLDER.to_string();
    }
    visible(repo_name(folder_with_no_name(repo, cx).unwrap_or(&repo.0)))
}

fn folder_with_no_name<'a>(repo: &RepoId, cx: &'a App) -> Option<&'a str> {
    cx.try_global::<KnownRepos>()
        .filter(|_| repo.has_no_name())
        .and_then(|known| known.folder_of(repo))
}

pub fn hue(repo_id: &str) -> usize {
    (fnv1a(repo_id.as_bytes()) % BADGE_HUES as u64) as usize
}

pub fn badge_hue(repo_or_folder: &str, cx: &App) -> usize {
    let repo = cx
        .try_global::<KnownRepos>()
        .and_then(|known| known.repo_now(repo_or_folder));
    hue(repo.map_or(repo_or_folder, |repo| &repo.0))
}

fn fnv1a(bytes: &[u8]) -> u64 {
    const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0000_0100_0000_01b3;
    bytes.iter().fold(OFFSET, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(PRIME)
    })
}

pub fn badge_unless_scratch(repo_or_folder: &str, size: BadgeSize, cx: &App) -> Option<Div> {
    (!is_scratch(repo_or_folder, cx)).then(|| repo_badge(repo_or_folder, size, cx))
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
        .line_height(px(size.code_size().max(8.)))
        .child(badge_code(repo_or_folder, cx))
}

pub fn all_repos_badge(size: BadgeSize, cx: &App) -> Div {
    div()
        .flex()
        .flex_none()
        .justify_center()
        .w(px(size.side()))
        .text_role(TextRole::BadgeCode, cx)
        .text_size(px(9.))
        .line_height(px(11.))
        .text_color(hsla(cx.palette().muted))
        .child("All")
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
    use serde_json::json;

    use super::*;

    const API: &str = "github.com/acme/api";
    const NO_REMOTE: &str = "local/9f2c4e1";
    const PLAIN_FOLDER: &str = "folder/9f2c4e1";

    fn session_in(folder: &str, repos: &[&str]) -> SessionInfo {
        let entry = |repo: &&str| json!({"repo": repo, "folder": folder});
        let repos: Vec<_> = repos.iter().map(entry).collect();
        serde_json::from_value(json!({
            "session": "course",
            "folders": [folder],
            "repos": repos,
            "mode": "ask",
            "model": null,
            "arms": [],
        }))
        .unwrap()
    }

    fn listed(repo: &str, folders: &[&str]) -> ListedRepo {
        ListedRepo {
            repo: RepoId(repo.to_string()),
            folders: folders.iter().map(PathBuf::from).collect(),
        }
    }

    #[gpui::test]
    fn a_repo_with_no_remote_has_the_letters_of_its_folder(cx: &mut TestAppContext) {
        cx.update(|cx| {
            use_repos(&[listed(NO_REMOTE, &["/work/web", "/old/api"])], cx);
            assert_eq!(badge_code(NO_REMOTE, cx), "WE");
            assert_eq!(badge_code("/work/web", cx), "WE");
            assert_eq!(name_of_repo(&RepoId(NO_REMOTE.to_string()), cx), "web");
        });
    }

    #[gpui::test]
    fn a_plain_folder_has_the_letters_of_its_name(cx: &mut TestAppContext) {
        cx.update(|cx| {
            use_repos(&[listed(PLAIN_FOLDER, &["/work/course"])], cx);
            assert_eq!(badge_code(PLAIN_FOLDER, cx), "CO");
            assert_eq!(badge_hue("/work/course", cx), hue(PLAIN_FOLDER));
        });
    }

    #[gpui::test]
    fn a_plain_folder_that_became_a_repo_keeps_its_letters(cx: &mut TestAppContext) {
        let info = session_in("/work/course", &[PLAIN_FOLDER, NO_REMOTE]);
        cx.update(|cx| {
            use_repos_of_a_session(&info, cx);
            use_repos(&[listed(NO_REMOTE, &["/work/course"])], cx);
            for id in [PLAIN_FOLDER, NO_REMOTE] {
                assert_eq!(badge_code(id, cx), "CO");
                assert_eq!(badge_hue(id, cx), hue(NO_REMOTE));
            }
        });
    }

    #[gpui::test]
    fn a_scratch_folder_has_no_badge(cx: &mut TestAppContext) {
        const SCRATCH: &str = "/work/.tako/scratch/session";
        let mut info = session_in(SCRATCH, &[PLAIN_FOLDER]);
        let has_a_badge =
            |key: &str, cx: &App| badge_unless_scratch(key, BadgeSize::Small, cx).is_some();
        cx.update(|cx| {
            gpui_component::init(cx);
            crate::theme::init(cx);
            use_repos_of_a_session(&info, cx);
            assert!(has_a_badge(PLAIN_FOLDER, cx));
            info.scratch = Some(PathBuf::from(SCRATCH));
            use_repos_of_a_session(&info, cx);
            assert!(!has_a_badge(PLAIN_FOLDER, cx));
            assert!(!has_a_badge(SCRATCH, cx));
            assert!(has_a_badge(NO_REMOTE, cx));
            let repo = RepoId(PLAIN_FOLDER.to_string());
            assert_eq!(name_of_repo(&repo, cx), "the scratch folder");
        });
    }

    #[gpui::test]
    fn a_repo_with_a_remote_keeps_the_letters_of_its_name(cx: &mut TestAppContext) {
        cx.update(|cx| {
            use_repos(&[listed(API, &["/work/backend"])], cx);
            assert_eq!(badge_code(API, cx), "AP");
            assert_eq!(name_of_repo(&RepoId(API.to_string()), cx), "api");
        });
    }

    #[gpui::test]
    fn the_name_of_a_repo_shows_hidden_characters(cx: &mut TestAppContext) {
        cx.update(|cx| {
            let repo = RepoId("github.com/acme/ap\u{200b}i".to_string());
            assert_eq!(name_of_repo(&repo, cx), "ap<U+200B>i");
            use_repos(&[listed(NO_REMOTE, &["/work/we\u{3164}b"])], cx);
            let no_remote = RepoId(NO_REMOTE.to_string());
            assert_eq!(name_of_repo(&no_remote, cx), "we<U+3164>b");
        });
    }

    #[gpui::test]
    fn every_folder_of_a_repo_has_the_repos_hue(cx: &mut TestAppContext) {
        let folders = ["/work/api", "/old/api", "/copies/api"];
        cx.update(|cx| {
            use_repos(&[listed(API, &folders)], cx);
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
