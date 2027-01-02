mod draw;
mod name;

use std::env;

use gpui::{
    App, AppContext, Context, Entity, FocusHandle, Focusable, SharedString, Subscription, Window,
};
use gpui_component::input::{InputEvent, InputState, TextareaState};
use tako_protocol::CallError;
use tako_protocol::bot::BotId;
use tako_protocol::bot::setup::{BotAddParams, BotAdded, BotPlace, NewTrigger};
use tako_protocol::definition::is_a_name;
use tako_protocol::types::InvalidParamsData;
use tako_terminal::visible;

pub(super) use self::draw::{WIDTH, answers, title};
use self::name::name_from;
use super::connect::Secret;
use super::empty::Idea;
use super::trigger::{TriggerChanged, TriggerForm};
use super::{BotsPage, InANarrowWindow, labels};
use crate::labels::home_path;
use crate::parts::pick_menu::{Line, PickEvent, PickMenu, PickRow};
use crate::parts::repo_badge::name_of_repo;
use crate::repo_place::{RepoPlace, last_used_first};

const MENU_WIDTH: f32 = 240.;
const FEWEST_LINES: usize = 3;
const MOST_LINES: usize = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Field {
    Goal,
    Name,
    Trigger,
    Repo,
    Whole,
}

impl Field {
    fn named(field: &str) -> Field {
        match field {
            "goal" => Field::Goal,
            "name" => Field::Name,
            "trigger" => Field::Trigger,
            "repo" | "folder" => Field::Repo,
            _ => Field::Whole,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pick {
    WhoseBot,
    WhereItWorks,
}

struct PlacesMenu {
    pick: Pick,
    menu: Entity<PickMenu>,
    places: Vec<Option<RepoPlace>>,
    _events: Subscription,
}

pub(super) struct NewBot {
    goal: Entity<TextareaState>,
    name: Entity<InputState>,
    suggested: String,
    trigger: Entity<TriggerForm>,
    shared_in: Option<RepoPlace>,
    works_in: Option<RepoPlace>,
    hint: Option<&'static str>,
    trouble: Option<(Field, String)>,
    menu: Option<PlacesMenu>,
    focus: FocusHandle,
    focus_before: Option<FocusHandle>,
    is_creating: bool,
    _changes: [Subscription; 3],
}

impl NewBot {
    fn goal(&self, cx: &App) -> String {
        self.goal.read(cx).value().trim().to_string()
    }

    fn name(&self, cx: &App) -> String {
        self.name.read(cx).value().trim().to_string()
    }

    fn needs_a_repo(&self, cx: &App) -> bool {
        let watches = matches!(
            self.trigger.read(cx).picked(cx),
            Some(NewTrigger::YourPullRequests { .. })
        );
        watches && self.shared_in.is_none() && self.works_in.is_none()
    }

    fn trouble_with(&self, field: Field) -> Option<&str> {
        let (of, why) = self.trouble.as_ref()?;
        (*of == field).then_some(why)
    }

    fn has_a_menu(&self, cx: &App) -> bool {
        self.menu.is_some() || self.trigger.read(cx).has_a_menu(cx)
    }
}

impl BotsPage {
    pub(super) fn open_the_form(
        &mut self,
        idea: Option<&Idea>,
        window: &mut Window,
        cx: &mut Context<BotsPage>,
    ) {
        let focus = cx.focus_handle();
        let focus_before = window.focused(cx);
        let goal_text = idea.map_or("", |idea| idea.goal);
        let name_text = idea.map_or("", |idea| idea.name);
        let goal = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(FEWEST_LINES, MOST_LINES)
                .default_value(goal_text)
        });
        let name = cx.new(|cx| InputState::new(window, cx).default_value(name_text));
        let (connection, clock) = (self.connection.clone(), self.clock.clone());
        let trigger = cx.new(|cx| TriggerForm::new(connection, clock, focus.clone(), window, cx));
        if let Some(idea) = idea {
            trigger.update(cx, |trigger, cx| trigger.show_times(idea.cron, window, cx));
        }
        let changes = [
            cx.subscribe_in(&goal, window, |page, _, event, window, cx| {
                if matches!(event, InputEvent::Change) {
                    page.name_it_after_its_goal(window, cx);
                    page.form_changed(cx);
                }
            }),
            cx.subscribe(&name, |page, _, event, cx| {
                if matches!(event, InputEvent::Change) {
                    page.form_changed(cx);
                }
            }),
            cx.subscribe(&trigger, |page, _, _: &TriggerChanged, cx| {
                page.form_changed(cx);
            }),
        ];
        goal.update(cx, |goal, cx| goal.focus(window, cx));
        let repos = last_used_first(self.connection.read(cx));
        let works_in = repos.into_iter().next();
        self.menu = None;
        self.form = Some(NewBot {
            goal,
            name,
            suggested: String::new(),
            trigger,
            shared_in: None,
            works_in: works_in.filter(|_| idea.is_some_and(|idea| idea.works_in_a_repo)),
            hint: idea.and_then(|idea| idea.hint),
            trouble: None,
            menu: None,
            focus,
            focus_before,
            is_creating: false,
            _changes: changes,
        });
        cx.notify();
    }

    fn name_it_after_its_goal(&mut self, window: &mut Window, cx: &mut Context<BotsPage>) {
        let Some(form) = &mut self.form else {
            return;
        };
        let typed = form.name(cx);
        if !typed.is_empty() && typed != form.suggested {
            return;
        }
        form.suggested = name_from(&form.goal(cx));
        let suggested = form.suggested.clone();
        form.name
            .update(cx, |name, cx| name.set_value(suggested, window, cx));
    }

    pub(super) fn close_the_form(&mut self, window: &mut Window, cx: &mut Context<BotsPage>) {
        if let Some(before) = self.form.take().and_then(|form| form.focus_before) {
            before.focus(window, cx);
        }
        cx.notify();
    }

    fn form_changed(&mut self, cx: &mut Context<BotsPage>) {
        if let Some(form) = &mut self.form {
            form.trouble = None;
        }
        cx.notify();
    }

    fn why_the_name_cant_be(&self, form: &NewBot, cx: &App) -> Option<String> {
        let name = form.name(cx);
        if name.is_empty() {
            return None;
        }
        if !is_a_name(&name) {
            return Some(labels::WHAT_A_NAME_IS.to_string());
        }
        let repo = form.shared_in.as_ref().map(|place| &place.repo);
        let mut bots = self.list.iter().flat_map(|list| &list.bots);
        bots.find(|bot| bot.id.name == name && bot.id.repo.as_ref() == repo)?;
        let repo = repo.map(|repo| name_of_repo(repo, cx));
        Some(labels::name_is_taken(&name, repo.as_deref()))
    }

    fn can_create(&self, form: &NewBot, cx: &App) -> bool {
        !form.is_creating
            && !form.goal(cx).is_empty()
            && !form.name(cx).is_empty()
            && self.why_the_name_cant_be(form, cx).is_none()
            && !form.needs_a_repo(cx)
            && form.trigger.read(cx).picked(cx).is_some()
    }

    fn open_the_places(&mut self, pick: Pick, window: &mut Window, cx: &mut Context<BotsPage>) {
        let Some(form) = &self.form else {
            return;
        };
        let now = match pick {
            Pick::WhoseBot => form.shared_in.clone(),
            Pick::WhereItWorks => form.works_in.clone(),
        };
        let only_for_me = PickRow {
            badge: None,
            label: labels::ONLY_FOR_ME.into(),
            right: SharedString::default(),
            is_on: now.is_none(),
        };
        let repos = last_used_first(self.connection.read(cx));
        let rows = repos
            .iter()
            .map(|place| place.row(now.as_ref() == Some(place), cx));
        let first = (pick == Pick::WhoseBot).then_some(only_for_me);
        let lines = first.into_iter().chain(rows).map(Line::Pick).collect();
        let places = (pick == Pick::WhoseBot).then_some(None).into_iter();
        let places = places.chain(repos.iter().cloned().map(Some)).collect();
        let menu = cx.new(|cx| PickMenu::new(lines, MENU_WIDTH, cx));
        menu.focus_handle(cx).focus(window, cx);
        let events = cx.subscribe_in(&menu, window, |page, _, event, window, cx| {
            page.picked_a_place(event, window, cx);
        });
        if let Some(form) = &mut self.form {
            form.menu = Some(PlacesMenu {
                pick,
                menu,
                places,
                _events: events,
            });
        }
        cx.notify();
    }

    fn picked_a_place(
        &mut self,
        event: &PickEvent,
        window: &mut Window,
        cx: &mut Context<BotsPage>,
    ) {
        let Some(form) = &mut self.form else {
            return;
        };
        let menu = form.menu.take();
        form.focus.focus(window, cx);
        if let (PickEvent::Picked(place), Some(menu)) = (event, menu)
            && let Some(place) = menu.places.get(*place).cloned()
        {
            match menu.pick {
                Pick::WhoseBot => form.shared_in = place,
                Pick::WhereItWorks => form.works_in = place,
            }
        }
        self.form_changed(cx);
    }

    fn works_in_no_repo(&mut self, cx: &mut Context<BotsPage>) {
        if let Some(form) = &mut self.form {
            form.works_in = None;
        }
        self.form_changed(cx);
    }

    fn create(&mut self, window: &mut Window, cx: &mut Context<BotsPage>) {
        let form = self.form.as_ref();
        let Some(form) = form.filter(|form| self.can_create(form, cx)) else {
            return;
        };
        let Some(trigger) = form.trigger.read(cx).picked(cx) else {
            return;
        };
        let comes_from_github = matches!(trigger, NewTrigger::Webhook { .. });
        let home = env::home_dir();
        let works_in = form.works_in.as_ref();
        let works_in = works_in.map(|place| home_path(&place.folder, home.as_deref()));
        let params = BotAddParams {
            name: form.name(cx),
            goal: form.goal(cx),
            trigger,
            place: match &form.shared_in {
                Some(place) => BotPlace::Repo {
                    folder: place.folder.clone(),
                },
                None => BotPlace::You { repo: works_in },
            },
        };
        let this_form = form.name.entity_id();
        let adding = self
            .connection
            .update(cx, |connection, cx| connection.add_bot(params, cx));
        if let Some(form) = &mut self.form {
            form.is_creating = true;
            form.trouble = None;
        }
        cx.spawn_in(window, async move |page, cx| {
            let added = adding.await;
            page.update_in(cx, |page, window, cx| {
                let form = page.form.as_ref();
                if form.is_some_and(|form| form.name.entity_id() == this_form) {
                    page.created(added, comes_from_github, window, cx);
                }
                page.read(cx);
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn created(
        &mut self,
        added: Result<BotAdded, CallError>,
        comes_from_github: bool,
        window: &mut Window,
        cx: &mut Context<BotsPage>,
    ) {
        match added {
            Ok(BotAdded { bot }) => self.show_the_new_bot(bot, comes_from_github, window, cx),
            Err(error) => {
                if let Some(form) = &mut self.form {
                    form.is_creating = false;
                    form.trouble = Some(what_is_wrong(&error));
                }
                cx.notify();
            }
        }
    }

    fn show_the_new_bot(
        &mut self,
        bot: BotId,
        comes_from_github: bool,
        window: &mut Window,
        cx: &mut Context<BotsPage>,
    ) {
        self.close_the_form(window, cx);
        self.select(bot.clone(), cx);
        self.narrow = InANarrowWindow::TheBot;
        if comes_from_github {
            self.show_the_steps(bot, Secret::New, window, cx);
        }
    }

    #[cfg(test)]
    pub(super) fn fill_the_form_for_a_preview(
        &mut self,
        what: &str,
        window: &mut Window,
        cx: &mut Context<BotsPage>,
    ) {
        use tako_protocol::bot::BotTrigger;

        let repos = last_used_first(self.connection.read(cx));
        let repo = repos.into_iter().next();
        self.open_the_form(None, window, cx);
        let form = self.form.as_mut().expect("the form didn't open");
        let (goal, name, trigger, is_shared) = match what {
            "your chat" => (
                "Read my new emails and tell me which ones need an answer.",
                "inbox-triage",
                BotTrigger::You,
                None,
            ),
            "set times" => (
                "Bump patch versions and open a PR.",
                "dependency-bumps",
                BotTrigger::Cron {
                    cron: "0 9 * * 1".to_string(),
                    when: String::new(),
                    next: None,
                },
                Some(true),
            ),
            "your prs" => (
                "Watch my open PRs until each one is merged.",
                "pr-watcher",
                BotTrigger::YourPullRequests { every_ms: 60_000 },
                Some(false),
            ),
            "a taken name" => (
                "Watch my open PRs until each one is merged.",
                "pr-watcher",
                BotTrigger::You,
                None,
            ),
            "a command" => (
                "Tell me when the deploy on staging changes.",
                "deploy-status",
                BotTrigger::Command {
                    run: "./scripts/deploy-status.sh".to_string(),
                    every_ms: 300_000,
                },
                Some(false),
            ),
            _ => (
                "Sort each new issue: add labels, and ask for what is missing.",
                "issue-triage",
                BotTrigger::Webhook {
                    events: vec!["issues".to_string(), "issue_comment".to_string()],
                },
                Some(true),
            ),
        };
        form.goal
            .update(cx, |field, cx| field.set_value(goal, window, cx));
        form.name
            .update(cx, |field, cx| field.set_value(name, window, cx));
        form.trigger
            .update(cx, |form, cx| form.show(&trigger, window, cx));
        match is_shared {
            Some(true) => form.shared_in = repo,
            Some(false) => form.works_in = repo,
            None => {}
        }
        cx.notify();
    }
}

fn what_is_wrong(error: &CallError) -> (Field, String) {
    let CallError::Rpc(rpc) = error else {
        return (Field::Whole, error.to_string());
    };
    let field = if rpc.code == tako_protocol::code::NAME_TAKEN {
        Field::Name
    } else {
        rpc.data_as::<InvalidParamsData>()
            .map_or(Field::Whole, |data| Field::named(&data.field))
    };
    (field, visible(&rpc.message))
}
