use gpui::{
    AnyElement, App, AppContext, Context, Div, Entity, FocusHandle, Focusable, InteractiveElement,
    IntoElement, ParentElement, SharedString, Stateful, StatefulInteractiveElement, Styled,
    Subscription, Window, div, px,
};
use tako_protocol::learner::Area;
use tako_protocol::note::{NoteAbout, NoteListFiltersResult, WrittenBy};

use super::{Filters, NotesPage};
use crate::labels::notes as labels;
use crate::labels::thousands;
use crate::parts::button::{NamedButton, is_a_stop_for_tab};
use crate::parts::dropdown::CHEVRON;
use crate::parts::menu::under_the_control;
use crate::parts::pick_menu::{Line, PickEvent, PickMenu, PickRow};
use crate::parts::repo_badge::{BadgeSize, name_of_repo, repo_badge};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const HEIGHT: f32 = 25.;
const REPO_WIDTH: f32 = 240.;
const AREA_WIDTH: f32 = 300.;
const LONGEST_NAME: f32 = 110.;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum MenuOf {
    Repo,
    Area,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Pick {
    About(Option<NoteAbout>),
    Area(Option<Area>),
}

pub(super) struct FilterMenu {
    of: MenuOf,
    picks: Vec<Pick>,
    view: Entity<PickMenu>,
    focus_before: Option<FocusHandle>,
    _events: Subscription,
}

impl MenuOf {
    const fn id(self) -> &'static str {
        match self {
            MenuOf::Repo => "filter-by-repo",
            MenuOf::Area => "filter-by-area",
        }
    }
}

impl Filters {
    pub fn is_none(&self) -> bool {
        *self == Filters::default()
    }

    pub fn only_who(&self) -> Option<WrittenBy> {
        let is_the_only_one = self.about.is_none() && self.area.is_none();
        self.by.filter(|_| is_the_only_one)
    }

    pub fn place(&self, cx: &App) -> Option<String> {
        match (&self.about, &self.area) {
            (_, Some(area)) => Some(name_of_area(area)),
            (Some(NoteAbout::Repo { repo }), None) => Some(name_of_repo(repo, cx)),
            (Some(NoteAbout::NoRepo) | None, None) => None,
        }
    }
}

fn name_of_area(area: &Area) -> String {
    let name = match area {
        Area::Code { path, .. } => path,
        Area::Concept { name } => name,
    };
    tako_terminal::visible(name)
}

fn chip(id: &'static str, name: impl Into<SharedString>, is_on: bool, cx: &App) -> Stateful<Div> {
    let palette = cx.palette();
    let active = hsla(palette.active);
    let hover = hsla(palette.fill);
    let chip = is_a_stop_for_tab(div().id(id).button_named(name))
        .debug_selector(move || id.to_string())
        .aria_selected(is_on)
        .flex()
        .flex_none()
        .items_center()
        .gap(px(5.))
        .h(px(HEIGHT))
        .px(px(8.))
        .rounded(px(6.))
        .border_1()
        .text_role(TextRole::Detail, cx)
        .cursor_pointer()
        .focus_visible(move |style| style.border_color(active));
    if is_on {
        chip.border_color(hsla(palette.tako_blue))
            .bg(hsla(palette.tako_blue))
            .text_color(hsla(palette.on_tako_blue))
    } else {
        chip.border_color(hsla(palette.border))
            .bg(hsla(palette.background))
            .text_color(hsla(palette.text))
            .hover(move |style| style.bg(hover))
    }
}

impl NotesPage {
    pub(super) fn filter_chips(&self, cx: &Context<NotesPage>) -> Div {
        let who = [
            ("notes-by-all", labels::ALL, None),
            ("notes-by-you", labels::YOU, Some(WrittenBy::You)),
            ("notes-by-bots", labels::BOTS, Some(WrittenBy::Bot)),
            ("notes-by-tako", labels::TAKO, Some(WrittenBy::Tako)),
        ];
        let who = who.map(|(id, name, by)| {
            chip(id, name, self.filters.by == by, cx)
                .child(name)
                .on_click(cx.listener(move |page, _, _, cx| {
                    page.filters.by = by;
                    page.look_again(cx);
                }))
        });
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(6.))
            .children(who)
            .child(self.filter_that_opens(MenuOf::Repo, cx))
            .child(self.filter_that_opens(MenuOf::Area, cx))
    }

    fn filter_that_opens(&self, of: MenuOf, cx: &Context<NotesPage>) -> Div {
        let cut = |name: String| div().max_w(px(LONGEST_NAME)).truncate().child(name);
        let (is_on, name, shown): (bool, String, AnyElement) = match (of, &self.filters) {
            (
                MenuOf::Repo,
                Filters {
                    about: Some(NoteAbout::Repo { repo }),
                    ..
                },
            ) => {
                let name = name_of_repo(repo, cx);
                let shown = div()
                    .flex()
                    .items_center()
                    .gap(px(5.))
                    .child(repo_badge(&repo.0, BadgeSize::Small, cx))
                    .child(cut(name.clone()));
                (true, name, shown.into_any_element())
            }
            (
                MenuOf::Repo,
                Filters {
                    about: Some(NoteAbout::NoRepo),
                    ..
                },
            ) => {
                let name = labels::NO_REPO;
                (true, name.to_string(), name.into_any_element())
            }
            (
                MenuOf::Area,
                Filters {
                    area: Some(area), ..
                },
            ) => {
                let name = name_of_area(area);
                (true, name.clone(), cut(name).into_any_element())
            }
            (MenuOf::Repo, _) => {
                let name = labels::REPO;
                (false, name.to_string(), name.into_any_element())
            }
            (MenuOf::Area, _) => {
                let name = labels::AREA;
                (false, name.to_string(), name.into_any_element())
            }
        };
        let menu = self.menu.as_ref().filter(|menu| menu.of == of);
        let control = chip(of.id(), name, is_on, cx).child(shown).child(CHEVRON);
        let control = match menu {
            Some(_) => control.border_color(hsla(cx.palette().active)),
            None => control.on_click(cx.listener(move |page, _, window, cx| {
                page.open_a_filter(of, window, cx);
            })),
        };
        let menu = menu.map(|menu| under_the_control(menu.view.clone(), gpui::Anchor::TopLeft));
        div().relative().flex_none().child(control).children(menu)
    }

    fn open_a_filter(&mut self, of: MenuOf, window: &mut Window, cx: &mut Context<NotesPage>) {
        let (lines, picks, width) = match of {
            MenuOf::Repo => {
                let total = self.listed.as_ref().map_or(0, |listed| listed.total);
                let (lines, picks) = repos(&self.to_filter, total, &self.filters, cx);
                (lines, picks, REPO_WIDTH)
            }
            MenuOf::Area => {
                let (lines, picks) = areas(&self.to_filter, &self.filters);
                (lines, picks, AREA_WIDTH)
            }
        };
        let view = cx.new(|cx| PickMenu::new(lines, width, cx));
        let focus_before = window.focused(cx);
        view.focus_handle(cx).focus(window, cx);
        let events = cx.subscribe_in(&view, window, |page, _, event, window, cx| {
            let Some(menu) = page.menu.take() else {
                return;
            };
            if let Some(before) = &menu.focus_before {
                before.focus(window, cx);
            }
            if let PickEvent::Picked(pick) = event {
                match menu.picks.get(*pick).cloned() {
                    Some(Pick::About(about)) => page.filters.about = about,
                    Some(Pick::Area(area)) => page.filters.area = area,
                    None => {}
                }
                page.look_again(cx);
            }
            cx.notify();
        });
        self.menu = Some(FilterMenu {
            of,
            picks,
            view,
            focus_before,
            _events: events,
        });
        cx.notify();
    }

    pub(super) fn clear_the_filters(&mut self, cx: &mut Context<NotesPage>) {
        self.filters = Filters::default();
        self.look_again(cx);
    }
}

fn repos(
    to_filter: &NoteListFiltersResult,
    total: u32,
    now: &Filters,
    cx: &App,
) -> (Vec<Line>, Vec<Pick>) {
    let mut lines = vec![Line::Pick(PickRow {
        badge: None,
        label: labels::ALL_REPOS.into(),
        right: thousands(total).into(),
        is_on: now.about.is_none(),
    })];
    let mut picks = vec![Pick::About(None)];
    for own in &to_filter.repos {
        let about = NoteAbout::Repo {
            repo: own.repo.clone(),
        };
        lines.push(Line::Pick(PickRow {
            badge: Some(own.repo.clone()),
            label: name_of_repo(&own.repo, cx).into(),
            right: thousands(own.notes).into(),
            is_on: now.about.as_ref() == Some(&about),
        }));
        picks.push(Pick::About(Some(about)));
    }
    if to_filter.no_repo > 0 {
        let about = NoteAbout::NoRepo;
        lines.push(Line::Pick(PickRow {
            badge: None,
            label: labels::NO_REPO.into(),
            right: thousands(to_filter.no_repo).into(),
            is_on: now.about.as_ref() == Some(&about),
        }));
        picks.push(Pick::About(Some(about)));
    }
    (lines, picks)
}

fn areas(to_filter: &NoteListFiltersResult, now: &Filters) -> (Vec<Line>, Vec<Pick>) {
    if to_filter.areas.is_empty() && now.area.is_none() {
        let says = [labels::NO_AREA_YET, labels::HOW_TO_LINK];
        return (says.map(|text| Line::Says(text.into())).into(), Vec::new());
    }
    let mut lines = vec![Line::Pick(PickRow {
        badge: None,
        label: labels::ALL_AREAS.into(),
        right: SharedString::default(),
        is_on: now.area.is_none(),
    })];
    let mut picks = vec![Pick::Area(None)];
    let is_concept = |area: &Area| matches!(area, Area::Concept { .. });
    for (heading, wants_concepts) in [(labels::CONCEPTS, true), (labels::CODE, false)] {
        let own = to_filter.areas.iter();
        let own = own.filter(|own| is_concept(&own.area) == wants_concepts);
        for (place, own) in own.enumerate() {
            if place == 0 {
                lines.push(Line::Heading(heading.into()));
            }
            let badge = match &own.area {
                Area::Code { repo, .. } => Some(repo.clone()),
                Area::Concept { .. } => None,
            };
            lines.push(Line::Pick(PickRow {
                badge,
                label: name_of_area(&own.area).into(),
                right: thousands(own.notes).into(),
                is_on: now.area.as_ref() == Some(&own.area),
            }));
            picks.push(Pick::Area(Some(own.area.clone())));
        }
    }
    (lines, picks)
}
