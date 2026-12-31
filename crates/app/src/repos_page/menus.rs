use gpui::{
    Anchor, AppContext, Context, Div, Entity, FocusHandle, Focusable, InteractiveElement,
    IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, Subscription,
    Window, div,
};
use tako_protocol::language_server::Language;
use tako_protocol::repo_settings::LearningDial;
use tako_protocol::storage::RepoId;

use super::list::Sort;
use super::servers::ServerPick;
use super::{ReposPage, labels};
use crate::arms_page::default_loop::loops_to_pick;
use crate::editor::language_server::labels::{About, option_detail, option_name};
use crate::parts::dropdown::{dropdown, dropdown_that_filters, dropdown_you_cant_open};
use crate::parts::menu::under_the_control;
use crate::settings_page::menu::{ChoiceMenu, Detail, MenuEvent, MenuKind};

const LOOPS_WIDTH: f32 = 208.;

pub(super) const EVERY_DIAL: [LearningDial; 3] = [
    LearningDial::Learn,
    LearningDial::Balanced,
    LearningDial::Ship,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum MenuOf {
    Sort,
    Dial,
    Loop,
    Server(Language, About),
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Pick {
    Sort(Sort),
    Only(Option<LearningDial>),
    Loop(RepoId, String),
    Server(ServerPick),
}

pub(super) struct OpenMenu {
    of: MenuOf,
    picks: Vec<Pick>,
    view: Entity<ChoiceMenu>,
    focus_before: Option<FocusHandle>,
    _events: Subscription,
}

impl MenuOf {
    const fn id(self) -> &'static str {
        match self {
            MenuOf::Sort => "sort-repos",
            MenuOf::Dial => "filter-by-dial",
            MenuOf::Loop => "repo-default-loop",
            MenuOf::Server(Language::Rust, About::WhereItRuns) => "where-rust-runs",
            MenuOf::Server(Language::Rust, About::ItsOwnCode) => "repo-code-of-rust",
            MenuOf::Server(Language::Typescript, About::WhereItRuns) => "where-typescript-runs",
            MenuOf::Server(Language::Typescript, About::ItsOwnCode) => "repo-code-of-typescript",
        }
    }

    const fn anchor(self) -> Anchor {
        match self {
            MenuOf::Sort | MenuOf::Dial => Anchor::TopRight,
            MenuOf::Loop | MenuOf::Server(..) => Anchor::TopLeft,
        }
    }
}

impl ReposPage {
    pub(super) fn opens_a_menu(
        &self,
        of: MenuOf,
        now: impl IntoElement,
        can_open: bool,
        cx: &Context<ReposPage>,
    ) -> Div {
        let id = of.id();
        let menu = self.menu.as_ref().filter(|menu| menu.of == of);
        let filters = of == MenuOf::Dial && self.only.is_some();
        let control = match (can_open, filters) {
            (false, _) => dropdown_you_cant_open(id, now, cx),
            (true, true) => dropdown_that_filters(id, now, cx),
            (true, false) => dropdown(id, now, cx),
        };
        let control = match menu {
            None if can_open => {
                control.on_click(cx.listener(move |page, _, window, cx| match of {
                    MenuOf::Sort => page.open_the_sort_menu(window, cx),
                    MenuOf::Dial => page.open_the_dial_menu(window, cx),
                    MenuOf::Loop => page.open_the_loop_menu(window, cx),
                    MenuOf::Server(language, about) => {
                        page.open_a_server_menu(language, about, window, cx);
                    }
                }))
            }
            _ => control,
        };
        let menu = menu.map(|menu| under_the_control(menu.view.clone(), of.anchor()));
        div()
            .relative()
            .flex_none()
            .child(control.debug_selector(move || id.to_string()))
            .children(menu)
    }

    pub(super) fn open_the_sort_menu(&mut self, window: &mut Window, cx: &mut Context<ReposPage>) {
        let choices = Sort::ALL.map(|sort| (sort.label().into(), Pick::Sort(sort)));
        self.open_menu(
            MenuOf::Sort,
            choices.into(),
            &Pick::Sort(self.sort),
            window,
            cx,
        );
    }

    pub(super) fn open_the_dial_menu(&mut self, window: &mut Window, cx: &mut Context<ReposPage>) {
        let any = (labels::ANY.into(), Pick::Only(None));
        let dials = EVERY_DIAL.map(|dial| (labels::dial(dial).into(), Pick::Only(Some(dial))));
        let choices = std::iter::once(any).chain(dials).collect();
        self.open_menu(MenuOf::Dial, choices, &Pick::Only(self.only), window, cx);
    }

    fn open_the_loop_menu(&mut self, window: &mut Window, cx: &mut Context<ReposPage>) {
        let Some(details) = &self.details else {
            return;
        };
        let repo = details.repo.clone();
        let loops = details.loops.as_deref().unwrap_or_default();
        let choices = loops_to_pick(loops, Some(&details.folder)).into_iter();
        let choices = choices
            .map(|choice| {
                let pick = Pick::Loop(repo.clone(), choice.name);
                (SharedString::from(choice.label), pick)
            })
            .collect();
        let now = Pick::Loop(repo.clone(), self.loop_of(&repo, cx));
        self.open_menu(MenuOf::Loop, choices, &now, window, cx);
    }

    pub(super) fn open_a_server_menu(
        &mut self,
        language: Language,
        about: About,
        window: &mut Window,
        cx: &mut Context<ReposPage>,
    ) {
        let Some((repo, choice)) = self.saved_choice(language) else {
            return;
        };
        let own = choice.own();
        let answers = choice.answers_to_pick();
        let details = answers.iter().map(|&answer| {
            let why_not = choice.why_you_cant_pick(about, answer);
            Detail {
                can_pick: why_not.is_none(),
                is_a_risk: why_not.is_none() && choice.runs_an_arms_code(about, answer),
                text: why_not
                    .unwrap_or_else(|| option_detail(about, answer, &choice.choices))
                    .into(),
            }
        });
        let details = details.collect();
        let pick = |answer| {
            Pick::Server(ServerPick {
                repo: repo.clone(),
                language,
                about,
                answer,
            })
        };
        let choices = answers
            .iter()
            .map(|&answer| (option_name(about, answer, own).into(), pick(answer)));
        let now = pick(match about {
            About::WhereItRuns => choice.run_in,
            About::ItsOwnCode => choice.repo_code,
        });
        let of = MenuOf::Server(language, about);
        self.open_menu_with(of, choices.collect(), details, &now, window, cx);
    }

    fn open_menu(
        &mut self,
        of: MenuOf,
        choices: Vec<(SharedString, Pick)>,
        now: &Pick,
        window: &mut Window,
        cx: &mut Context<ReposPage>,
    ) {
        self.open_menu_with(of, choices, Vec::new(), now, window, cx);
    }

    fn open_menu_with(
        &mut self,
        of: MenuOf,
        choices: Vec<(SharedString, Pick)>,
        details: Vec<Detail>,
        now: &Pick,
        window: &mut Window,
        cx: &mut Context<ReposPage>,
    ) {
        let (names, picks): (Vec<SharedString>, Vec<Pick>) = choices.into_iter().unzip();
        let picked = picks.iter().position(|pick| pick == now);
        let view = cx.new(|cx| {
            let menu = ChoiceMenu::new(names, picked, MenuKind::Plain, window, cx);
            match of {
                MenuOf::Sort | MenuOf::Dial => menu,
                MenuOf::Loop => menu.with_width(LOOPS_WIDTH),
                MenuOf::Server(..) => menu.with_details(details),
            }
        });
        let focus_before = window.focused(cx);
        view.focus_handle(cx).focus(window, cx);
        let events = cx.subscribe_in(&view, window, |page, _, event, window, cx| {
            let menu = page.close_the_menu(window, cx);
            if let (MenuEvent::Picked(choice), Some(menu)) = (event, menu) {
                page.picked_in_a_menu(menu.picks.get(*choice).cloned(), window, cx);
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

    fn close_the_menu(
        &mut self,
        window: &mut Window,
        cx: &mut Context<ReposPage>,
    ) -> Option<OpenMenu> {
        let menu = self.menu.take()?;
        if let Some(before) = &menu.focus_before {
            before.focus(window, cx);
        }
        cx.notify();
        Some(menu)
    }

    fn picked_in_a_menu(
        &mut self,
        pick: Option<Pick>,
        window: &mut Window,
        cx: &mut Context<ReposPage>,
    ) {
        match pick {
            Some(Pick::Sort(sort)) => self.sort = sort,
            Some(Pick::Only(dial)) => self.only = dial,
            Some(Pick::Loop(repo, name)) => self.set_the_loop(repo, name, cx),
            Some(Pick::Server(pick)) => self.pick_for_a_server(pick, window, cx),
            None => {}
        }
        self.look_again(cx);
    }
}
