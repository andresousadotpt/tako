use gpui::{
    AnyElement, App, AppContext, Context, Div, Entity, FocusHandle, Focusable, InteractiveElement,
    IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, Subscription,
    Window, div, px,
};
use tako_protocol::learner::{GraphShow, MapSort, RepoOnTheMap, WorkedOn};
use tako_protocol::storage::RepoId;

use super::{BrainMap, View};
use crate::labels::brain_map as labels;
use crate::parts::button::NamedButton;
use crate::parts::dropdown::dropdown;
use crate::parts::menu::under_the_control;
use crate::parts::pick_menu::{Line, PickEvent, PickMenu, PickRow};
use crate::parts::repo_badge::{BadgeSize, name_of_repo, repo_badge};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const WIDTH: f32 = 290.;
const MOST_MATCHES: usize = 50;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum MenuOf {
    Repos,
    Sorts,
    WorkedOn,
    Show,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Pick {
    Repo(Option<RepoId>),
    Sort(MapSort),
    WorkedOn(WorkedOn),
    Show(GraphShow),
}

pub(super) struct OpenMenu {
    of: MenuOf,
    picks: Vec<Pick>,
    view: Entity<PickMenu>,
    focus_before: Option<FocusHandle>,
    _events: Subscription,
}

type Lines = (Vec<Line>, Vec<Pick>);

impl MenuOf {
    const fn id(self) -> &'static str {
        match self {
            MenuOf::Repos => "pick-a-repo",
            MenuOf::Sorts => "sort-the-list",
            MenuOf::WorkedOn => "worked-on",
            MenuOf::Show => "show-in-the-graph",
        }
    }
}

impl BrainMap {
    pub(super) fn repo_dropdown(&self, cx: &Context<BrainMap>) -> Div {
        let shown = self.shown_repo();
        let name = shown.map_or_else(
            || labels::ALL_REPOS.to_string(),
            |repo| name_of_repo(repo, cx),
        );
        let badge = shown.map(|repo| repo_badge(&repo.0, BadgeSize::Medium, cx));
        let value = div()
            .flex()
            .items_center()
            .gap(px(6.))
            .text_role(TextRole::Button, cx)
            .text_color(hsla(cx.palette().text))
            .children(badge)
            .child(name.clone());
        self.dropdown_that_opens(MenuOf::Repos, name, value, cx)
    }

    pub(super) fn dropdown_that_opens(
        &self,
        of: MenuOf,
        name: impl Into<SharedString>,
        value: impl IntoElement,
        cx: &Context<BrainMap>,
    ) -> Div {
        let menu = self.menu.as_ref().filter(|menu| menu.of == of);
        let control = dropdown(of.id(), value, cx)
            .button_named(name)
            .debug_selector(move || of.id().to_string());
        let control: AnyElement = match menu {
            Some(_) => control
                .border_color(hsla(cx.palette().active))
                .into_any_element(),
            None => control
                .on_click(cx.listener(move |page, _, window, cx| page.open_menu(of, window, cx)))
                .into_any_element(),
        };
        let menu = menu.map(|menu| under_the_control(menu.view.clone(), gpui::Anchor::TopLeft));
        div().relative().flex_none().child(control).children(menu)
    }

    fn lines_of(&self, of: MenuOf, typed: &str, cx: &App) -> Lines {
        match of {
            MenuOf::Repos => self.repos_to_pick(typed, cx),
            MenuOf::Sorts => sorts(self.map.sort),
            MenuOf::WorkedOn => times(self.graph.worked_on),
            MenuOf::Show => self.what_to_show(),
        }
    }

    fn open_menu(&mut self, of: MenuOf, window: &mut Window, cx: &mut Context<BrainMap>) {
        let (lines, picks) = self.lines_of(of, "", cx);
        let view = cx.new(|cx| {
            let menu = PickMenu::new(lines, WIDTH, cx);
            match of {
                MenuOf::Repos => menu.with_search(window, cx),
                MenuOf::Sorts | MenuOf::WorkedOn | MenuOf::Show => menu,
            }
        });
        let focus_before = window.focused(cx);
        view.focus_handle(cx).focus(window, cx);
        let events = cx.subscribe_in(&view, window, |page, _, event, window, cx| match event {
            PickEvent::Typed(typed) => page.find_in_the_menu(typed, cx),
            PickEvent::Picked(pick) => {
                let picks = page.close_menu(window, cx);
                if let Some(pick) = picks.into_iter().nth(*pick) {
                    page.take(pick, cx);
                }
            }
            PickEvent::Closed => {
                page.close_menu(window, cx);
            }
        });
        self.menu = Some(OpenMenu {
            of,
            picks,
            view,
            focus_before,
            _events: events,
        });
        cx.notify();
    }

    fn find_in_the_menu(&mut self, typed: &str, cx: &mut Context<BrainMap>) {
        let Some(of) = self.menu.as_ref().map(|menu| menu.of) else {
            return;
        };
        let (lines, picks) = self.lines_of(of, typed, cx);
        if let Some(menu) = &mut self.menu {
            menu.picks = picks;
            menu.view.update(cx, |menu, cx| menu.show(lines, cx));
        }
    }

    fn close_menu(&mut self, window: &mut Window, cx: &mut Context<BrainMap>) -> Vec<Pick> {
        let Some(menu) = self.menu.take() else {
            return Vec::new();
        };
        if let Some(before) = &menu.focus_before {
            before.focus(window, cx);
        }
        cx.notify();
        menu.picks
    }

    fn take(&mut self, pick: Pick, cx: &mut Context<BrainMap>) {
        match pick {
            Pick::Repo(repo) => self.pick_the_repo(repo, cx),
            Pick::Sort(sort) => {
                self.map.sort = sort;
                self.read_the_map(cx);
            }
            Pick::WorkedOn(worked_on) => self.show_repos_of(worked_on, cx),
            Pick::Show(show) => self.show_only(show, cx),
        }
    }

    fn what_to_show(&self) -> Lines {
        let shown = self.graph.drawn().map(|graph| graph.shown);
        let row = |show: GraphShow| {
            Line::Pick(PickRow {
                badge: None,
                label: labels::show(show).into(),
                right: labels::shown_areas(show, shown).into(),
                is_on: show == self.graph.show,
            })
        };
        let heading = Line::Heading(labels::SHOW.into());
        let lines = std::iter::once(heading).chain(labels::SHOWS.map(row));
        (lines.collect(), labels::SHOWS.map(Pick::Show).into())
    }

    fn repos_to_pick(&self, typed: &str, cx: &App) -> Lines {
        let repos = self.repos.read().map_or(&[][..], Vec::as_slice);
        if typed.is_empty() {
            self.repos_of_the_month(repos, cx)
        } else {
            self.repos_that_match(repos, typed, cx)
        }
    }

    fn repos_of_the_month(&self, repos: &[RepoOnTheMap], cx: &App) -> Lines {
        let mut lines = Vec::new();
        let mut picks = Vec::new();
        if self.view == View::Graph {
            lines.push(Line::Pick(PickRow {
                badge: None,
                label: labels::ALL_REPOS.into(),
                right: SharedString::default(),
                is_on: self.repo.is_none(),
            }));
            picks.push(Pick::Repo(None));
        }
        let this_month = || repos.iter().filter(|own| own.this_month);
        if this_month().next().is_some() {
            lines.push(Line::Heading(labels::THIS_MONTH.into()));
        }
        for own in this_month() {
            lines.push(self.row_of(own, cx));
            picks.push(Pick::Repo(Some(own.repo.clone())));
        }
        let more = repos.len() - this_month().count();
        if more > 0 {
            lines.push(Line::Heading(labels::more_repos(more).into()));
        }
        (lines, picks)
    }

    fn repos_that_match(&self, repos: &[RepoOnTheMap], typed: &str, cx: &App) -> Lines {
        let typed_small = typed.to_lowercase();
        let has_it = |own: &&RepoOnTheMap| {
            name_of_repo(&own.repo, cx)
                .to_lowercase()
                .contains(&typed_small)
        };
        let found: Vec<&RepoOnTheMap> = repos.iter().filter(has_it).take(MOST_MATCHES).collect();
        if found.is_empty() {
            let says = Line::Says(labels::no_repo_matches(typed).into());
            return (vec![says], Vec::new());
        }
        let lines = found.iter().map(|own| self.row_of(own, cx)).collect();
        let picks = found.iter().map(|own| Pick::Repo(Some(own.repo.clone())));
        (lines, picks.collect())
    }

    fn row_of(&self, own: &RepoOnTheMap, cx: &App) -> Line {
        let shown = self.shown_repo();
        Line::Pick(PickRow {
            badge: Some(own.repo.clone()),
            label: name_of_repo(&own.repo, cx).into(),
            right: labels::known(own).into(),
            is_on: shown == Some(&own.repo),
        })
    }
}

fn sorts(now: MapSort) -> Lines {
    let row = |sort: MapSort| {
        Line::Pick(PickRow {
            badge: None,
            label: labels::sort(sort).into(),
            right: SharedString::default(),
            is_on: sort == now,
        })
    };
    let lines = labels::SORTS.map(row).into();
    (lines, labels::SORTS.map(Pick::Sort).into())
}

fn times(now: WorkedOn) -> Lines {
    let row = |worked_on: WorkedOn| {
        Line::Pick(PickRow {
            badge: None,
            label: labels::worked_on(worked_on).into(),
            right: SharedString::default(),
            is_on: worked_on == now,
        })
    };
    let heading = Line::Heading(labels::WORKED_ON.into());
    let lines = std::iter::once(heading).chain(labels::TIMES.map(row));
    (lines.collect(), labels::TIMES.map(Pick::WorkedOn).into())
}
