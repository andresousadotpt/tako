pub(super) mod draw;
mod goal;
pub(super) mod labels;
pub(super) mod mode;
mod new_rule;
mod reach;
mod rows;
mod rules;
mod servers;
mod starts_with;

use std::path::PathBuf;

use gpui::{AppContext, Context, Entity, Focusable, SharedString, Subscription, Task, Window};
use tako_protocol::CallError;
use tako_protocol::bot::setup::{BotChange, BotSaveParams, BotSaved};
use tako_protocol::bot::{Bot, BotContent, BotFields, BotId, Reports};
use tako_protocol::loop_file::LoopList;
use tako_protocol::mcp_server::McpServerList;
use tako_terminal::visible;

use self::goal::GoalEditor;
use self::new_rule::NewRule;
pub(super) use self::starts_with::NewStart;
use super::tabs::BotTab;
use super::{BotsPage, labels as page_labels};
use crate::pick_a_loop::loops_for_a_bot;
use crate::settings_page::menu::{ChoiceMenu, MenuEvent, MenuKind};

const REPORTS: [Option<Reports>; 3] = [None, Some(Reports::Notification), Some(Reports::Tako)];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Setting {
    Goal,
    Mode,
    Rules,
    Loop,
    Reports,
    Face,
    Knowledge,
    Servers,
}

struct LoopChoice {
    name: Option<String>,
    label: String,
}

struct SettingMenu {
    setting: Setting,
    menu: Entity<ChoiceMenu>,
    _events: Subscription,
}

#[derive(Default)]
pub(super) struct Settings {
    loops: LoopList,
    servers: Option<(BotId, McpServerList)>,
    trouble: Option<(BotId, Setting, String)>,
    menu: Option<SettingMenu>,
    goal: Option<GoalEditor>,
    new_rule: Option<NewRule>,
    pub new_start: Option<NewStart>,
    is_saving: bool,
    reading: Option<Task<()>>,
}

impl Settings {
    pub fn close(&mut self) {
        self.trouble = None;
        self.menu = None;
        self.goal = None;
        self.new_rule = None;
        self.new_start = None;
    }

    fn saved(&mut self, setting: Setting) {
        match setting {
            Setting::Goal => self.goal = None,
            Setting::Rules => self.new_rule = None,
            _ => {}
        }
    }

    fn trouble_with(&self, bot: &BotId, setting: Setting) -> Option<&str> {
        let (of, about, why) = self.trouble.as_ref()?;
        (of == bot && *about == setting).then_some(why)
    }
}

fn its_repo(bot: &Bot) -> Option<PathBuf> {
    bot.id.repo.as_ref()?;
    bot.path.ancestors().nth(3).map(PathBuf::from)
}

fn fields_of(bot: &Bot) -> Option<&BotFields> {
    match &bot.content {
        BotContent::Fields(fields) => Some(fields),
        BotContent::Error(_) => None,
    }
}

impl BotsPage {
    pub(super) fn read_for_settings(&mut self, cx: &mut Context<BotsPage>) {
        let Some(bot) = self.selected_bot().filter(|_| self.tab == BotTab::Settings) else {
            return;
        };
        let (id, folders) = (bot.id.clone(), Vec::from_iter(its_repo(bot)));
        let (loops, servers) = self.connection.update(cx, |connection, cx| {
            (
                connection.list_loops(folders, cx),
                connection.mcp_servers_of_bot(id.clone(), cx),
            )
        });
        self.settings.reading = Some(cx.spawn(async move |page, cx| {
            let (loops, servers) = (loops.await, servers.await);
            page.update(cx, |page, cx| {
                if let Ok(loops) = loops {
                    page.settings.loops = loops;
                }
                if let Ok(servers) = servers {
                    page.settings.servers = Some((id, servers));
                }
                cx.notify();
            })
            .ok();
        }));
    }

    fn change(&mut self, setting: Setting, change: BotChange, cx: &mut Context<BotsPage>) {
        if let Some((_, hash)) = self.selected_and_its_hash() {
            self.change_what_it_read(setting, hash, change, cx);
        }
    }

    fn change_what_it_read(
        &mut self,
        setting: Setting,
        hash: String,
        change: BotChange,
        cx: &mut Context<BotsPage>,
    ) {
        let Some((id, _)) = self.selected_and_its_hash() else {
            return;
        };
        let params = BotSaveParams {
            bot: id.clone(),
            hash,
            change,
        };
        let saving = self
            .connection
            .update(cx, |connection, cx| connection.save_bot(params, cx));
        self.follow_the_save(id, setting, saving, cx);
    }

    pub(super) fn selected_and_its_hash(&self) -> Option<(BotId, String)> {
        if self.settings.is_saving {
            return None;
        }
        let bot = self.selected_bot()?;
        Some((bot.id.clone(), fields_of(bot)?.hash.clone()))
    }

    pub(super) fn follow_the_save(
        &mut self,
        bot: BotId,
        setting: Setting,
        saving: Task<Result<BotSaved, CallError>>,
        cx: &mut Context<BotsPage>,
    ) {
        self.settings.is_saving = true;
        self.settings.trouble = None;
        cx.spawn(async move |page, cx| {
            let saved = saving.await;
            let listing = page.update(cx, |page, cx| {
                page.connection
                    .update(cx, |connection, cx| connection.list_bots(cx))
            });
            let Ok(listing) = listing else {
                return;
            };
            let listed = listing.await;
            page.update(cx, |page, cx| {
                page.settings.is_saving = false;
                let is_saved = saved.is_ok();
                match saved {
                    Ok(_) => page.settings.saved(setting),
                    Err(error) => {
                        let why = page_labels::cant_do("save it", &error);
                        page.settings.trouble = Some((bot, setting, why));
                    }
                }
                page.listed(listed, cx);
                if !is_saved {
                    page.edit_the_newest_goal();
                }
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn edit_the_newest_goal(&mut self) {
        let newest = self.selected_bot().and_then(fields_of);
        let newest = newest.map(|fields| fields.hash.clone());
        if let (Some(editor), Some(hash)) = (&mut self.settings.goal, newest) {
            editor.hash = hash;
        }
    }

    fn say_why_not(
        &mut self,
        bot: BotId,
        setting: Setting,
        why: String,
        cx: &mut Context<BotsPage>,
    ) {
        self.settings.trouble = Some((bot, setting, why));
        cx.notify();
    }

    fn loop_choices(
        &self,
        bot: &Bot,
        fields: &BotFields,
        cx: &Context<BotsPage>,
    ) -> Vec<LoopChoice> {
        let folders = Vec::from_iter(its_repo(bot));
        let none = LoopChoice {
            name: None,
            label: labels::NO_LOOP.to_string(),
        };
        let found = loops_for_a_bot(&self.settings.loops.files, &folders, cx);
        let found = found.into_iter().map(|choice| LoopChoice {
            name: Some(choice.name),
            label: choice.label,
        });
        let mut choices: Vec<LoopChoice> = std::iter::once(none).chain(found).collect();
        if choices.iter().all(|choice| choice.name != fields.loop_name) {
            choices.push(LoopChoice {
                label: fields.loop_name.as_deref().map(visible).unwrap_or_default(),
                name: fields.loop_name.clone(),
            });
        }
        choices
    }

    fn open_the_loops(&mut self, window: &mut Window, cx: &mut Context<BotsPage>) {
        let Some((bot, fields)) = self
            .selected_bot()
            .and_then(|bot| Some((bot, fields_of(bot)?)))
        else {
            return;
        };
        let choices = self.loop_choices(bot, fields, cx);
        let on = choices
            .iter()
            .position(|choice| choice.name == fields.loop_name);
        let (names, shown): (Vec<_>, Vec<_>) = choices
            .into_iter()
            .map(|choice| (choice.name, choice.label))
            .unzip();
        let pick = move |picked: usize| BotChange::Loop(names[picked].clone());
        self.open_a_menu(Setting::Loop, shown, on, pick, window, cx);
    }

    fn open_the_reports(&mut self, window: &mut Window, cx: &mut Context<BotsPage>) {
        let Some(fields) = self.selected_bot().and_then(fields_of) else {
            return;
        };
        let on = REPORTS.iter().position(|one| *one == fields.reports);
        let shown = REPORTS.map(|one| labels::report(one).to_string()).into();
        let pick = |picked: usize| BotChange::Reports(REPORTS[picked]);
        self.open_a_menu(Setting::Reports, shown, on, pick, window, cx);
    }

    fn open_a_menu(
        &mut self,
        setting: Setting,
        shown: Vec<String>,
        on: Option<usize>,
        pick: impl Fn(usize) -> BotChange + 'static,
        window: &mut Window,
        cx: &mut Context<BotsPage>,
    ) {
        let shown = shown.into_iter().map(SharedString::from).collect();
        let focus_before = window.focused(cx);
        let menu = cx.new(|cx| ChoiceMenu::new(shown, on, MenuKind::Plain, window, cx));
        menu.focus_handle(cx).focus(window, cx);
        let events = cx.subscribe_in(&menu, window, move |page, _, event, window, cx| {
            page.settings.menu = None;
            if let Some(before) = &focus_before {
                before.focus(window, cx);
            }
            if let MenuEvent::Picked(picked) = event
                && on != Some(*picked)
            {
                page.change(setting, pick(*picked), cx);
            }
            cx.notify();
        });
        self.settings.menu = Some(SettingMenu {
            setting,
            menu,
            _events: events,
        });
        cx.notify();
    }
}
