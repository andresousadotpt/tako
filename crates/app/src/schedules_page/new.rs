use gpui::{
    App, AppContext, Context, Entity, FocusHandle, Focusable, SharedString, Subscription, Window,
};
use gpui_component::input::{InputEvent, InputState};
use tako_protocol::CallError;
use tako_protocol::schedule::{ScheduleAddParams, ScheduleAdded, SchedulePlace};
use tako_protocol::types::InvalidParamsData;
use tako_terminal::visible;

use super::{SchedulesPage, labels};
use crate::parts::pick_menu::{Line, PickEvent, PickMenu, PickRow};
use crate::repo_place::{RepoPlace, last_used_first};
use crate::set_times::{SetTimes, TimesChanged};

const WHERE_WIDTH: f32 = 240.;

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

pub(super) struct PlacesMenu {
    pub menu: Entity<PickMenu>,
    places: Vec<Option<RepoPlace>>,
    _events: Subscription,
}

pub(super) struct NewSchedule {
    pub name: Entity<InputState>,
    pub command: Entity<InputState>,
    pub times: Entity<SetTimes>,
    pub folder: Entity<InputState>,
    pub place: Option<RepoPlace>,
    pub trouble: Option<(Field, String)>,
    pub menu: Option<PlacesMenu>,
    pub focus: FocusHandle,
    is_creating: bool,
    focus_before: Option<FocusHandle>,
    _changes: [Subscription; 3],
    _times: Subscription,
}

fn typed(field: &Entity<InputState>, cx: &App) -> String {
    field.read(cx).value().trim().to_string()
}

impl NewSchedule {
    pub fn can_be_created(&self, cx: &App) -> bool {
        !self.is_creating
            && !typed(&self.name, cx).is_empty()
            && !typed(&self.command, cx).is_empty()
            && self.times.read(cx).line(cx).is_some()
    }

    pub fn has_a_menu(&self, cx: &App) -> bool {
        self.menu.is_some() || self.times.read(cx).has_a_menu()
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
        let folder = field("", labels::HOME);
        let fields = [&name, &command, &folder];
        let changes = fields.map(|field| {
            cx.subscribe(field, |page, _, event, cx| {
                if matches!(event, InputEvent::Change) {
                    page.form_changed(cx);
                }
            })
        });
        let focus = cx.focus_handle();
        let (connection, clock) = (self.connection.clone(), self.clock.clone());
        let times = cx.new(|cx| SetTimes::new(connection, clock, focus.clone(), window, cx));
        let times_changed = cx.subscribe(&times, |page, _, _: &TimesChanged, cx| {
            page.form_changed(cx);
        });
        name.update(cx, |name, cx| name.focus(window, cx));
        self.form = Some(NewSchedule {
            name,
            command,
            times,
            folder,
            place: None,
            trouble: None,
            menu: None,
            focus,
            is_creating: false,
            focus_before,
            _changes: changes,
            _times: times_changed,
        });
        cx.notify();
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
        cx.notify();
    }

    pub(super) fn open_the_places(&mut self, window: &mut Window, cx: &mut Context<SchedulesPage>) {
        let Some(form) = &self.form else {
            return;
        };
        let now = form.place.clone();
        let row = |place: &Option<RepoPlace>, cx: &App| match place {
            Some(repo) => repo.row(*place == now, cx),
            None => PickRow {
                badge: None,
                label: labels::ONLY_FOR_ME.into(),
                right: SharedString::default(),
                is_on: now.is_none(),
            },
        };
        let repos = last_used_first(self.connection.read(cx));
        let places: Vec<Option<RepoPlace>> = std::iter::once(None)
            .chain(repos.into_iter().map(Some))
            .collect();
        let lines = places.iter().map(|place| Line::Pick(row(place, cx)));
        let lines = lines.collect();
        let view = cx.new(|cx| PickMenu::new(lines, WHERE_WIDTH, cx));
        view.focus_handle(cx).focus(window, cx);
        let events = cx.subscribe_in(&view, window, |page, _, event, window, cx| {
            page.picked_a_place(event, window, cx);
        });
        if let Some(form) = &mut self.form {
            form.menu = Some(PlacesMenu {
                menu: view,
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
        cx: &mut Context<SchedulesPage>,
    ) {
        let form = self.form.as_ref();
        let picked = match (event, form.and_then(|form| form.menu.as_ref())) {
            (PickEvent::Picked(pick), Some(menu)) => menu.places.get(*pick).cloned(),
            _ => None,
        };
        if let Some(form) = self.close_the_form_menu(window, cx)
            && let Some(place) = picked
        {
            form.place = place;
        }
        self.form_changed(cx);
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
        let Some(cron) = form.times.read(cx).line(cx) else {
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
        let place = last_used_first(self.connection.read(cx)).into_iter().next();
        let Some(form) = &mut self.form else {
            return;
        };
        let mut fill = |field: &Entity<InputState>, text: &'static str| {
            field.update(cx, |field, cx| field.set_value(text, window, cx));
        };
        if when == "cron" {
            fill(&form.name, "weekly-cleanup");
            fill(&form.command, "./cleanup.sh");
            fill(&form.folder, "~/scripts");
            form.times.update(cx, |times, cx| {
                times.show("0 9 * * 8", window, cx);
                times.write_a_cron_line(window, cx);
            });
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
