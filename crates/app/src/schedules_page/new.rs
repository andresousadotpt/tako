use std::cmp::Reverse;
use std::path::PathBuf;

use gpui::{
    App, AppContext, Context, Entity, FocusHandle, Focusable, SharedString, Subscription, Task,
    Window,
};
use gpui_component::input::{InputEvent, InputState};
use jiff::civil::Time;
use tako_protocol::CallError;
use tako_protocol::schedule::{CronRead, ScheduleAddParams, ScheduleAdded, SchedulePlace};
use tako_protocol::storage::RepoId;
use tako_protocol::types::InvalidParamsData;
use tako_terminal::visible;

use super::{SchedulesPage, labels};
use crate::parts::pick_menu::{Line, PickEvent, PickMenu, PickRow};
use crate::parts::repo_badge::name_of_repo;
use crate::settings_page::menu::{ChoiceMenu, MenuEvent, MenuKind};

const WHERE_WIDTH: f32 = 240.;
const DAYS_WIDTH: f32 = 140.;
const FIRST_TIME: &str = "09:00";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum When {
    Hour,
    Day,
    Week,
    Cron,
}

impl When {
    pub const ALL: [When; 4] = [When::Hour, When::Day, When::Week, When::Cron];

    pub const fn label(self) -> &'static str {
        match self {
            When::Hour => "Every hour",
            When::Day => "Every day",
            When::Week => "Every week",
            When::Cron => "Cron",
        }
    }

    pub const fn id(self) -> &'static str {
        match self {
            When::Hour => "every-hour",
            When::Day => "every-day",
            When::Week => "every-week",
            When::Cron => "own-cron-line",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Place {
    pub repo: RepoId,
    pub folder: PathBuf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Field {
    Name,
    Command,
    When,
    Folder,
    Whole,
}

impl Field {
    fn named(field: &str) -> Field {
        match field {
            "name" => Field::Name,
            "run" => Field::Command,
            "cron" => Field::When,
            "folder" => Field::Folder,
            _ => Field::Whole,
        }
    }
}

pub(super) enum FormMenu {
    Days {
        menu: Entity<ChoiceMenu>,
        _events: Subscription,
    },
    Places {
        menu: Entity<PickMenu>,
        places: Vec<Option<Place>>,
        _events: Subscription,
    },
}

pub(super) struct NewSchedule {
    pub name: Entity<InputState>,
    pub command: Entity<InputState>,
    pub time: Entity<InputState>,
    pub cron: Entity<InputState>,
    pub folder: Entity<InputState>,
    pub when: When,
    pub weekday: usize,
    pub place: Option<Place>,
    pub read: Option<CronRead>,
    pub trouble: Option<(Field, String)>,
    pub menu: Option<FormMenu>,
    pub focus: FocusHandle,
    is_creating: bool,
    focus_before: Option<FocusHandle>,
    reading: Task<()>,
    _events: [Subscription; 5],
}

fn typed(field: &Entity<InputState>, cx: &App) -> String {
    field.read(cx).value().trim().to_string()
}

fn cron_line(when: When, weekday: usize, time: &str, line: &str) -> Result<String, &'static str> {
    if when == When::Hour {
        return Ok("0 * * * *".to_string());
    }
    if when == When::Cron {
        return Ok(line.to_string());
    }
    let time: Time = Time::strptime("%H:%M", time).map_err(|_| labels::A_TIME_LOOKS_LIKE)?;
    let day = match when {
        When::Week => ((weekday + 1) % labels::DAYS.len()).to_string(),
        _ => "*".to_string(),
    };
    Ok(format!("{} {} * * {day}", time.minute(), time.hour()))
}

impl NewSchedule {
    fn cron_line(&self, cx: &App) -> Result<String, &'static str> {
        let (time, line) = (typed(&self.time, cx), typed(&self.cron, cx));
        cron_line(self.when, self.weekday, &time, &line)
    }

    pub fn can_be_created(&self, cx: &App) -> bool {
        !self.is_creating
            && !typed(&self.name, cx).is_empty()
            && !typed(&self.command, cx).is_empty()
            && matches!(self.read, Some(CronRead::Runs { .. }))
    }

    pub fn trouble_with(&self, field: Field) -> Option<&str> {
        let (of, why) = self.trouble.as_ref()?;
        (*of == field).then_some(why)
    }
}

impl SchedulesPage {
    pub(super) fn open_the_form(&mut self, window: &mut Window, cx: &mut Context<SchedulesPage>) {
        let focus_before = window.focused(cx);
        let mut field = |first: &str, hint: &'static str| {
            let first = first.to_string();
            cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder(hint)
                    .default_value(first)
            })
        };
        let name = field("", "");
        let command = field("", "");
        let time = field(FIRST_TIME, FIRST_TIME);
        let cron = field("", "");
        let folder = field("", labels::HOME);
        let fields = [&name, &command, &time, &cron, &folder];
        let events = fields.map(|field| {
            cx.subscribe(field, |page, _, event, cx| {
                if matches!(event, InputEvent::Change) {
                    page.form_changed(cx);
                }
            })
        });
        name.update(cx, |name, cx| name.focus(window, cx));
        self.form = Some(NewSchedule {
            name,
            command,
            time,
            cron,
            folder,
            when: When::Week,
            weekday: 0,
            place: None,
            read: None,
            trouble: None,
            menu: None,
            focus: cx.focus_handle(),
            is_creating: false,
            focus_before,
            reading: Task::ready(()),
            _events: events,
        });
        self.form_changed(cx);
    }

    pub(super) fn close_the_form(&mut self, window: &mut Window, cx: &mut Context<SchedulesPage>) {
        if let Some(before) = self.form.take().and_then(|form| form.focus_before) {
            before.focus(window, cx);
        }
        cx.notify();
    }

    fn form_changed(&mut self, cx: &mut Context<SchedulesPage>) {
        let Some(form) = &mut self.form else {
            return;
        };
        form.trouble = None;
        match form.cron_line(cx) {
            Ok(line) if line.is_empty() => {
                form.reading = Task::ready(());
                form.read = None;
            }
            Ok(line) => self.read_the_cron_line(line, cx),
            Err(message) => {
                form.reading = Task::ready(());
                form.read = Some(CronRead::Wrong {
                    message: message.to_string(),
                });
            }
        }
        cx.notify();
    }

    fn read_the_cron_line(&mut self, line: String, cx: &mut Context<SchedulesPage>) {
        let reading = self
            .connection
            .update(cx, |connection, cx| connection.read_cron(line, cx));
        let Some(form) = &mut self.form else {
            return;
        };
        form.reading = cx.spawn(async move |page, cx| {
            let read = reading.await;
            page.update(cx, |page, cx| {
                if let Some(form) = &mut page.form {
                    form.read = Some(read.unwrap_or_else(|error| CronRead::Wrong {
                        message: error.to_string(),
                    }));
                }
                cx.notify();
            })
            .ok();
        });
    }

    pub(super) fn pick_when(&mut self, when: When, cx: &mut Context<SchedulesPage>) {
        if let Some(form) = &mut self.form {
            form.when = when;
        }
        self.form_changed(cx);
    }

    pub(super) fn open_the_days(&mut self, window: &mut Window, cx: &mut Context<SchedulesPage>) {
        let Some(form) = &self.form else {
            return;
        };
        let days = labels::DAYS.map(SharedString::from).into();
        let picked = Some(form.weekday);
        let view = cx.new(|cx| {
            ChoiceMenu::new(days, picked, MenuKind::Plain, window, cx).with_width(DAYS_WIDTH)
        });
        view.focus_handle(cx).focus(window, cx);
        let events = cx.subscribe_in(&view, window, |page, _, event, window, cx| {
            if let Some(form) = page.close_the_form_menu(window, cx)
                && let MenuEvent::Picked(day) = event
            {
                form.weekday = *day;
            }
            page.form_changed(cx);
        });
        self.show_the_form_menu(
            FormMenu::Days {
                menu: view,
                _events: events,
            },
            cx,
        );
    }

    pub(super) fn open_the_places(&mut self, window: &mut Window, cx: &mut Context<SchedulesPage>) {
        let Some(form) = &self.form else {
            return;
        };
        let now = form.place.clone();
        let row = |place: &Option<Place>, cx: &App| PickRow {
            badge: place.as_ref().map(|place| place.repo.clone()),
            label: match place {
                Some(place) => name_of_repo(&place.repo, cx).into(),
                None => labels::ONLY_FOR_ME.into(),
            },
            right: SharedString::default(),
            is_on: *place == now,
        };
        let places: Vec<Option<Place>> = std::iter::once(None)
            .chain(self.places(cx).into_iter().map(Some))
            .collect();
        let lines = places.iter().map(|place| Line::Pick(row(place, cx)));
        let lines = lines.collect();
        let view = cx.new(|cx| PickMenu::new(lines, WHERE_WIDTH, cx));
        view.focus_handle(cx).focus(window, cx);
        let events = cx.subscribe_in(&view, window, |page, _, event, window, cx| {
            page.picked_a_place(event, window, cx);
        });
        self.show_the_form_menu(
            FormMenu::Places {
                menu: view,
                places,
                _events: events,
            },
            cx,
        );
    }

    fn places(&self, cx: &App) -> Vec<Place> {
        let connection = self.connection.read(cx);
        let last_used = &connection.known_folders().last_used;
        let used = |folder: &PathBuf| Reverse(last_used.get(folder).copied());
        let mut places: Vec<Place> = connection
            .repos()
            .iter()
            .filter_map(|listed| {
                Some(Place {
                    repo: listed.repo.clone(),
                    folder: listed
                        .folders
                        .iter()
                        .min_by_key(|folder| used(folder))?
                        .clone(),
                })
            })
            .collect();
        places.sort_by_key(|place| used(&place.folder));
        places
    }

    fn picked_a_place(
        &mut self,
        event: &PickEvent,
        window: &mut Window,
        cx: &mut Context<SchedulesPage>,
    ) {
        let form = self.form.as_ref();
        let picked = match (event, form.and_then(|form| form.menu.as_ref())) {
            (PickEvent::Picked(pick), Some(FormMenu::Places { places, .. })) => {
                places.get(*pick).cloned()
            }
            _ => None,
        };
        if let Some(form) = self.close_the_form_menu(window, cx)
            && let Some(place) = picked
        {
            form.place = place;
        }
        self.form_changed(cx);
    }

    fn show_the_form_menu(&mut self, menu: FormMenu, cx: &mut Context<SchedulesPage>) {
        if let Some(form) = &mut self.form {
            form.menu = Some(menu);
        }
        cx.notify();
    }

    fn close_the_form_menu(
        &mut self,
        window: &mut Window,
        cx: &mut Context<SchedulesPage>,
    ) -> Option<&mut NewSchedule> {
        let form = self.form.as_mut()?;
        form.menu = None;
        form.focus.focus(window, cx);
        Some(form)
    }

    pub(super) fn create(&mut self, window: &mut Window, cx: &mut Context<SchedulesPage>) {
        let Some(form) = self.form.as_mut().filter(|form| form.can_be_created(cx)) else {
            return;
        };
        let Ok(cron) = form.cron_line(cx) else {
            return;
        };
        form.is_creating = true;
        form.trouble = None;
        let folder = Some(typed(&form.folder, cx)).filter(|folder| !folder.is_empty());
        let params = ScheduleAddParams {
            name: typed(&form.name, cx),
            run: typed(&form.command, cx),
            cron,
            place: match &form.place {
                Some(place) => SchedulePlace::Repo {
                    folder: place.folder.clone(),
                },
                None => SchedulePlace::You { folder },
            },
        };
        let field = form.name.entity_id();
        let adding = self
            .connection
            .update(cx, |connection, cx| connection.add_schedule(params, cx));
        cx.spawn_in(window, async move |page, cx| {
            let added = adding.await;
            page.update_in(cx, |page, window, cx| {
                let form = page.form.as_ref();
                if form.is_some_and(|form| form.name.entity_id() == field) {
                    page.created(added, window, cx);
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
        added: Result<ScheduleAdded, CallError>,
        window: &mut Window,
        cx: &mut Context<SchedulesPage>,
    ) {
        match added {
            Ok(_) => self.close_the_form(window, cx),
            Err(error) => {
                if let Some(form) = &mut self.form {
                    form.is_creating = false;
                    form.trouble = Some(what_is_wrong(&error));
                }
                cx.notify();
            }
        }
    }

    #[cfg(test)]
    pub(super) fn fill_the_form_for_a_preview(
        &mut self,
        when: &str,
        window: &mut Window,
        cx: &mut Context<SchedulesPage>,
    ) {
        self.open_the_form(window, cx);
        let place = self.places(cx).into_iter().next();
        let Some(form) = &mut self.form else {
            return;
        };
        let mut fill = |field: &Entity<InputState>, text: &'static str| {
            field.update(cx, |field, cx| field.set_value(text, window, cx));
        };
        if when == "cron" {
            fill(&form.name, "weekly-cleanup");
            fill(&form.command, "./cleanup.sh");
            fill(&form.cron, "0 9 * * 8");
            fill(&form.folder, "~/scripts");
            form.when = When::Cron;
            let cron = form.cron.clone();
            cron.update(cx, |cron, cx| cron.focus(window, cx));
        } else {
            fill(&form.name, "stale-branches");
            fill(&form.command, "ts-node scripts/stale-branches.ts");
            form.place = place;
        }
        self.form_changed(cx);
    }
}

fn what_is_wrong(error: &CallError) -> (Field, String) {
    let CallError::Rpc(rpc) = error else {
        return (Field::Whole, error.to_string());
    };
    let field = rpc.data_as::<InvalidParamsData>();
    let field = field.map_or(Field::Whole, |data| Field::named(&data.field));
    let field = if rpc.code == tako_protocol::code::NAME_TAKEN {
        Field::Name
    } else {
        field
    };
    (field, visible(&rpc.message))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_choice_writes_its_cron_line() {
        let line = |when, weekday, time| cron_line(when, weekday, time, "5 4 * * *");
        assert_eq!(line(When::Hour, 0, "").unwrap(), "0 * * * *");
        assert_eq!(line(When::Day, 0, "03:05").unwrap(), "5 3 * * *");
        assert_eq!(line(When::Week, 0, "9:00").unwrap(), "0 9 * * 1");
        assert_eq!(line(When::Week, 6, "09:00").unwrap(), "0 9 * * 0");
        assert_eq!(line(When::Cron, 0, "").unwrap(), "5 4 * * *");
    }

    #[test]
    fn a_time_that_isnt_one_says_what_it_looks_like() {
        for wrong in ["", "9", "25:00", "09:00 now"] {
            assert_eq!(
                cron_line(When::Day, 0, wrong, ""),
                Err("A time looks like 09:00.")
            );
        }
    }
}
