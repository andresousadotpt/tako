use gpui::{
    AppContext, Context, Div, Entity, FocusHandle, Focusable, InteractiveElement, IntoElement,
    ParentElement, SharedString, Stateful, StatefulInteractiveElement, Styled, Subscription, Task,
    Window, div, px,
};
use gpui_component::Icon;
use gpui_kit_assets::IconName;
use tako_protocol::CallError;
use tako_protocol::note::{
    CodeToLink, Note, NoteFindLinksParams, NoteFindLinksResult, NoteLinkParams, NoteLinks,
};
use tako_protocol::storage::RepoId;
use tako_terminal::visible;

use super::OpenNote;
use super::disk::look_again;
use crate::labels::notes as labels;
use crate::notes_page::pick_menu::{Line, PickEvent, PickMenu, PickRow};
use crate::parts::button::{ButtonKind, button, text_button};
use crate::parts::menu::under_the_control;
use crate::parts::repo_badge::{BadgeSize, name_of_repo, repo_badge};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const WIDTH: f32 = 300.;
const LONGEST_LINK: f32 = 220.;
const CROSS: f32 = 12.;

#[derive(Debug, Clone, PartialEq, Eq)]
enum Link {
    Repo(RepoId),
    Code(String),
    Concept(String),
}

pub(super) struct LinkMenu {
    picks: Vec<Link>,
    view: Entity<PickMenu>,
    focus_before: Option<FocusHandle>,
    finding: Task<()>,
    _events: Subscription,
}

impl Link {
    fn all_of(links: &NoteLinks) -> Vec<Link> {
        let repo = links.repo.iter().filter(|_| links.code.is_empty());
        let code = links.code.iter().cloned().map(Link::Code);
        let concepts = links.concepts.iter().cloned().map(Link::Concept);
        let repo = repo.cloned().map(Link::Repo);
        repo.chain(code).chain(concepts).collect()
    }

    fn added_to(self, links: &NoteLinks) -> NoteLinks {
        let mut links = links.clone();
        match self {
            Link::Repo(repo) => links.repo = Some(repo),
            Link::Code(path) => links.code.push(path),
            Link::Concept(name) => links.concepts.push(name),
        }
        links
    }

    fn removed_from(&self, links: &NoteLinks) -> NoteLinks {
        let mut links = links.clone();
        match self {
            Link::Repo(_) => {
                links.repo = None;
                links.code.clear();
            }
            Link::Code(path) => links.code.retain(|own| own != path),
            Link::Concept(name) => links.concepts.retain(|own| own != name),
        }
        links
    }
}

impl OpenNote {
    pub(super) fn can_link(&self) -> bool {
        self.text().is_some_and(|text| !text.is_the_whole_file)
    }

    pub(super) fn links_row(&self, cx: &Context<OpenNote>) -> Div {
        let palette = cx.palette();
        let links = self.links();
        let shown = Link::all_of(&links);
        let label = if shown.is_empty() {
            labels::LINKS_TO_NOTHING
        } else {
            labels::LINKED_TO
        };
        let chips = shown
            .into_iter()
            .enumerate()
            .map(|(place, link)| self.link_chip(place, link, links.repo.as_ref(), cx));
        div()
            .flex()
            .flex_1()
            .flex_wrap()
            .items_center()
            .justify_end()
            .gap(px(8.))
            .child(
                div()
                    .text_role(TextRole::Detail, cx)
                    .text_color(hsla(palette.muted))
                    .child(label),
            )
            .children(chips)
            .child(self.add_a_link(cx))
    }

    fn link_chip(
        &self,
        place: usize,
        link: Link,
        repo: Option<&RepoId>,
        cx: &Context<OpenNote>,
    ) -> Div {
        let palette = cx.palette();
        let (badge, name) = match &link {
            Link::Repo(repo) => (Some(repo.clone()), name_of_repo(repo, cx)),
            Link::Code(path) => (repo.cloned(), visible(path)),
            Link::Concept(name) => (None, visible(name)),
        };
        let selector = format!("link-to-{name}");
        let remove_selector = format!("remove-link-to-{name}");
        let can_link = self.can_link();
        let remove = text_button(
            div().id(("remove-link", place)),
            labels::remove_the_link(&name),
            cx,
        )
        .debug_selector(move || remove_selector)
        .text_color(hsla(palette.muted))
        .child(Icon::new(IconName::X).size(px(CROSS)))
        .on_click(cx.listener(move |note, _, _, cx| {
            let links = link.removed_from(&note.links());
            note.change_links(links, cx);
        }));
        div()
            .debug_selector(move || selector)
            .flex()
            .flex_none()
            .items_center()
            .gap(px(5.))
            .h(px(28.))
            .px(px(8.))
            .rounded(px(6.))
            .border_1()
            .border_color(hsla(palette.border))
            .bg(hsla(palette.background))
            .text_role(TextRole::Detail, cx)
            .text_color(hsla(palette.text))
            .children(badge.map(|repo| repo_badge(&repo.0, BadgeSize::Medium, cx)))
            .child(div().max_w(px(LONGEST_LINK)).truncate().child(name))
            .children(can_link.then_some(remove))
    }

    fn add_a_link(&self, cx: &Context<OpenNote>) -> Div {
        let kind = if self.can_link() {
            ButtonKind::Secondary
        } else {
            ButtonKind::Waiting
        };
        let control = button("add-a-link", labels::ADD_A_LINK, kind, cx)
            .debug_selector(|| "add-a-link".to_string());
        let control: Stateful<Div> = match &self.link_menu {
            None if self.can_link() => control
                .on_click(cx.listener(|note, _, window, cx| note.open_the_link_menu(window, cx))),
            _ => control,
        };
        let menu = self
            .link_menu
            .as_ref()
            .map(|menu| under_the_control(menu.view.clone(), gpui::Anchor::TopRight));
        div().relative().flex_none().child(control).children(menu)
    }

    fn open_the_link_menu(&mut self, window: &mut Window, cx: &mut Context<OpenNote>) {
        self.cant_change = None;
        let view = cx.new(|cx| PickMenu::new(Vec::new(), WIDTH, cx).with_search(window, cx));
        let focus_before = window.focused(cx);
        let events = cx.subscribe_in(&view, window, |note, _, event, window, cx| match event {
            PickEvent::Typed(query) => note.find_links(query.clone(), cx),
            PickEvent::Picked(pick) => {
                let menu = note.close_the_link_menu(window, cx);
                let link = menu.and_then(|menu| menu.picks.get(*pick).cloned());
                if let Some(link) = link {
                    let links = link.added_to(&note.links());
                    note.change_links(links, cx);
                }
            }
            PickEvent::Closed => {
                note.close_the_link_menu(window, cx);
            }
        });
        self.link_menu = Some(LinkMenu {
            picks: Vec::new(),
            view: view.clone(),
            focus_before,
            finding: Task::ready(()),
            _events: events,
        });
        view.focus_handle(cx).focus(window, cx);
        self.find_links(String::new(), cx);
        cx.notify();
    }

    fn close_the_link_menu(
        &mut self,
        window: &mut Window,
        cx: &mut Context<OpenNote>,
    ) -> Option<LinkMenu> {
        let menu = self.link_menu.take()?;
        if let Some(before) = &menu.focus_before {
            before.focus(window, cx);
        }
        cx.notify();
        Some(menu)
    }

    fn find_links(&mut self, query: String, cx: &mut Context<OpenNote>) {
        let repo = self.links().repo;
        let params = NoteFindLinksParams {
            query: query.clone(),
            repo,
        };
        let finding = self
            .connection
            .update(cx, |connection, cx| connection.find_note_links(params, cx));
        let finding = cx.spawn(async move |note, cx| {
            let found = finding.await;
            note.update(cx, |note, cx| note.show_what_fits(&query, found, cx))
                .ok();
        });
        if let Some(menu) = &mut self.link_menu {
            menu.finding = finding;
        }
    }

    fn show_what_fits(
        &mut self,
        query: &str,
        found: Result<NoteFindLinksResult, CallError>,
        cx: &mut Context<OpenNote>,
    ) {
        let links = self.links();
        let (lines, picks) = match found {
            Ok(found) => lines_of(&found, &links, query, &|repo| name_of_repo(repo, cx)),
            Err(error) => {
                let why = labels::without_its_code(&error.to_string());
                (vec![Line::Says(why.into())], Vec::new())
            }
        };
        if let Some(menu) = &mut self.link_menu {
            menu.picks = picks;
            menu.view.update(cx, |view, cx| view.show(lines, cx));
        }
    }

    pub(super) fn link_a_new_note(&mut self, cx: &mut Context<OpenNote>) {
        let wanted = std::mem::take(&mut self.links_of_a_new_note);
        if wanted != self.links() {
            self.change_links(wanted, cx);
        }
    }

    fn change_links(&mut self, links: NoteLinks, cx: &mut Context<OpenNote>) {
        self.cant_change = None;
        cx.notify();
        if self.row.is_none() {
            self.links_of_a_new_note = links;
            return;
        }
        let saving = self.save(cx);
        let (turn, window) = (self.turn.clone(), self.window);
        cx.spawn(async move |note, cx| {
            saving.await;
            let _turn = turn.lock().await;
            look_again(&note, window, cx).await;
            let linking = note.update(cx, |note, cx| {
                let file = note.text()?.file.as_ref()?;
                let params = NoteLinkParams {
                    note: note.id()?.clone(),
                    version: file.disk.version(),
                    links,
                };
                let connection = note.connection.clone();
                Some(connection.update(cx, |connection, cx| connection.link_note(params, cx)))
            });
            let Ok(Some(linking)) = linking else {
                return;
            };
            let linked = linking.await;
            note.update(cx, |note, cx| note.linked(linked, cx)).ok();
            look_again(&note, window, cx).await;
        })
        .detach();
    }

    fn linked(&mut self, linked: Result<Note, CallError>, cx: &mut Context<OpenNote>) {
        match linked {
            Ok(row) => self.row = Some(row),
            Err(error) => self.cant_change = Some(labels::cant_change(&error.to_string())),
        }
        cx.notify();
    }

    pub(super) fn cant_change_line(&self, cx: &Context<OpenNote>) -> Option<impl IntoElement> {
        let palette = cx.palette();
        self.cant_change.clone().map(|text| {
            div()
                .debug_selector(|| "cant-link-note".to_string())
                .flex_none()
                .px(px(14.))
                .py(px(10.))
                .border_b_1()
                .border_color(hsla(palette.border))
                .bg(hsla(palette.subtle))
                .text_role(TextRole::Detail, cx)
                .text_color(hsla(palette.soon))
                .child(text)
        })
    }
}

fn lines_of(
    found: &NoteFindLinksResult,
    links: &NoteLinks,
    query: &str,
    name_of: &dyn Fn(&RepoId) -> String,
) -> (Vec<Line>, Vec<Link>) {
    let (mut lines, mut picks) = (Vec::new(), Vec::new());
    let mut add = |lines: &mut Vec<Line>, link: Link, badge: Option<&RepoId>, right: &str| {
        let label = match &link {
            Link::Repo(repo) => name_of(repo),
            Link::Code(path) => visible(path),
            Link::Concept(name) => visible(name),
        };
        lines.push(Line::Pick(PickRow {
            badge: badge.cloned(),
            label: label.into(),
            right: SharedString::from(right.to_string()),
            is_on: false,
        }));
        picks.push(link);
    };
    if links.repo.is_none() && !found.repos.is_empty() {
        lines.push(Line::Heading(labels::YOUR_REPOS.into()));
        for repo in &found.repos {
            add(&mut lines, Link::Repo(repo.clone()), Some(repo), "");
        }
    }
    let code = found.code.iter().map(|code| match code {
        CodeToLink::File { path } => (path, labels::FILE),
        CodeToLink::Folder { path } => (path, labels::FOLDER),
    });
    let code: Vec<_> = code
        .filter(|(path, _)| !links.code.contains(path))
        .collect();
    let is_about = links.repo.as_ref().filter(|_| query.is_empty());
    if let Some(repo) = &links.repo {
        let heading = match is_about {
            Some(_) => Some(labels::this_note_is_about(&name_of(repo))),
            None => (!code.is_empty()).then(|| labels::files_in(&name_of(repo))),
        };
        lines.extend(heading.map(|text| Line::Heading(text.into())));
        for (path, kind) in code {
            add(&mut lines, Link::Code(path.clone()), Some(repo), kind);
        }
    }
    let is_new = |name: &&String| !links.concepts.contains(name);
    let concepts: Vec<&String> = found.concepts.iter().filter(is_new).collect();
    if !concepts.is_empty() {
        lines.push(Line::Heading(labels::CONCEPTS.into()));
        for name in concepts {
            add(
                &mut lines,
                Link::Concept(name.clone()),
                None,
                labels::CONCEPT,
            );
        }
    }
    if picks.is_empty() {
        if !query.is_empty() {
            lines.push(Line::Says(labels::nothing_has(query).into()));
        }
        lines.push(Line::Says(labels::THE_SCRIBE_ADDS_CONCEPTS.into()));
    }
    if let Some(repo) = is_about {
        let remove = labels::remove_it_first(&name_of(repo));
        lines.push(Line::Says(remove.into()));
    }
    (lines, picks)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn api() -> RepoId {
        RepoId("example.com/api".to_string())
    }

    fn texts(found: &NoteFindLinksResult, links: &NoteLinks, query: &str) -> Vec<String> {
        let name = |repo: &RepoId| repo.0.replace("example.com/", "");
        let (lines, picks) = lines_of(found, links, query, &name);
        let picked = lines.iter().filter(|line| matches!(line, Line::Pick(_)));
        assert_eq!(picked.count(), picks.len());
        let text = |line: &Line| match line {
            Line::Heading(text) => format!("# {text}"),
            Line::Says(text) => format!("({text})"),
            Line::Pick(row) => format!("{} {}", row.label, row.right).trim().to_string(),
        };
        lines.iter().map(text).collect()
    }

    #[test]
    fn a_note_with_no_repo_gets_your_repos_first() {
        let found = NoteFindLinksResult {
            repos: vec![api()],
            code: Vec::new(),
            concepts: vec!["idempotency".to_string()],
        };
        let expected = ["# Your repos", "api", "# Concepts", "idempotency concept"];
        assert_eq!(texts(&found, &NoteLinks::default(), ""), expected);
    }

    #[test]
    fn a_note_with_a_repo_shows_its_files_and_no_other_repo() {
        let links = NoteLinks {
            repo: Some(api()),
            ..NoteLinks::default()
        };
        let folder = |path: &str| CodeToLink::Folder {
            path: path.to_string(),
        };
        let found = NoteFindLinksResult {
            code: vec![folder("lib/")],
            ..NoteFindLinksResult::default()
        };
        let about = [
            "# This note is about api",
            "lib/ folder",
            "(Remove api to pick another repo.)",
        ];
        assert_eq!(texts(&found, &links, ""), about);
        let searched = ["# Files and folders in api", "lib/ folder"];
        assert_eq!(texts(&found, &links, "lib"), searched);
    }

    #[test]
    fn a_search_with_no_match_says_so() {
        let nothing = NoteFindLinksResult::default();
        let says = [
            "(No file or concept has “kafka”.)",
            "(The Scribe adds concepts as you work.)",
        ];
        assert_eq!(texts(&nothing, &NoteLinks::default(), "kafka"), says);
    }

    #[test]
    fn a_repo_leaves_with_its_code() {
        let links = NoteLinks {
            repo: Some(api()),
            code: vec!["lib/".to_string()],
            concepts: vec!["retries".to_string()],
        };
        let left = Link::Repo(api()).removed_from(&links);
        assert_eq!((left.repo, left.code), (None, Vec::new()));
        assert_eq!(left.concepts, ["retries"]);
        let shown = Link::all_of(&links);
        let code = Link::Code("lib/".to_string());
        assert_eq!(shown, [code, Link::Concept("retries".to_string())]);
    }
}
