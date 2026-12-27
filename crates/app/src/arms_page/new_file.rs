use std::path::PathBuf;

use gpui::{App, AppContext, Context, Entity, FocusHandle, Subscription, Window};
use gpui_component::input::{InputEvent, InputState};
use tako_protocol::definition::{
    CopyOf, DefinitionCreateParams, DefinitionKind, DefinitionPlace, NewDefinitionPlace,
};

use super::{ArmsPage, Show, Tab, labels};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Original {
    pub copy: CopyOf,
    pub shown_name: String,
}

pub struct NewFile {
    pub kind: DefinitionKind,
    pub name: Entity<InputState>,
    pub place: NewDefinitionPlace,
    pub repo: Option<PathBuf>,
    pub original: Option<Original>,
    pub is_creating: bool,
    pub trouble: Option<String>,
    pub focus: FocusHandle,
    focus_before: Option<FocusHandle>,
    _events: Subscription,
}

impl NewFile {
    fn typed(&self, cx: &App) -> String {
        self.name.read(cx).value().trim().to_string()
    }

    pub fn can_be_created(&self, cx: &App) -> bool {
        !self.is_creating && !self.typed(cx).is_empty()
    }
}

impl ArmsPage {
    pub fn open_an_empty_form(&mut self, window: &mut Window, cx: &mut Context<ArmsPage>) {
        let (kind, original) = match self.tab {
            Tab::Arms => (DefinitionKind::Arm, None),
            Tab::Loops => (
                DefinitionKind::Loop,
                self.loops_to_copy(cx).into_iter().next(),
            ),
        };
        self.open_form(kind, original, String::new(), window, cx);
    }

    pub(super) fn copy(
        &mut self,
        kind: DefinitionKind,
        original: Original,
        window: &mut Window,
        cx: &mut Context<ArmsPage>,
    ) {
        let name = format!("{}-copy", original.copy.name);
        self.open_form(kind, Some(original), name, window, cx);
    }

    fn open_form(
        &mut self,
        kind: DefinitionKind,
        original: Option<Original>,
        first_name: String,
        window: &mut Window,
        cx: &mut Context<ArmsPage>,
    ) {
        let focus_before = window.focused(cx);
        let end = first_name.len();
        let name = cx.new(|cx| InputState::new(window, cx).default_value(first_name));
        name.update(cx, |name, cx| {
            name.focus(window, cx);
            name.set_selected_range(0..end, cx);
        });
        let events = cx.subscribe(&name, |page, _, event, cx| {
            if matches!(event, InputEvent::Change) {
                page.forget_the_trouble(cx);
            }
        });
        let repo = match self.shown(cx) {
            Show::Repo(folder) => Some(folder),
            Show::Global | Show::AllRepos => self.first_repo(cx),
        };
        self.form = Some(NewFile {
            kind,
            name,
            place: NewDefinitionPlace::You,
            repo,
            original,
            is_creating: false,
            trouble: None,
            focus: cx.focus_handle(),
            focus_before,
            _events: events,
        });
        cx.notify();
    }

    fn forget_the_trouble(&mut self, cx: &mut Context<ArmsPage>) {
        if let Some(form) = &mut self.form {
            form.trouble = None;
        }
        cx.notify();
    }

    pub fn put_it_in(&mut self, place: NewDefinitionPlace, cx: &mut Context<ArmsPage>) {
        if let Some(form) = &mut self.form {
            form.place = place;
            form.trouble = None;
        }
        cx.notify();
    }

    pub(super) fn copy_the_stages_of(&mut self, original: Original, cx: &mut Context<ArmsPage>) {
        if let Some(form) = &mut self.form {
            form.original = Some(original);
        }
        cx.notify();
    }

    pub(super) fn close_form(&mut self, window: &mut Window, cx: &mut Context<ArmsPage>) {
        if let Some(before) = self.form.take().and_then(|form| form.focus_before) {
            before.focus(window, cx);
        }
        cx.notify();
    }

    pub(super) fn create(&mut self, window: &mut Window, cx: &mut Context<ArmsPage>) {
        let Some(form) = self.form.as_mut().filter(|form| form.can_be_created(cx)) else {
            return;
        };
        form.is_creating = true;
        form.trouble = None;
        let field = form.name.entity_id();
        let name = form.typed(cx);
        let params = DefinitionCreateParams {
            kind: form.kind,
            name: name.clone(),
            place: form.place.clone(),
            copy_of: form.original.as_ref().map(|original| original.copy.clone()),
        };
        let creating = self.connection.update(cx, |connection, cx| {
            connection.create_definition(params, cx)
        });
        self.creating = cx.spawn_in(window, async move |page, cx| {
            let created = creating.await;
            page.update_in(cx, |page, window, cx| {
                page.read_again(cx);
                let Some(form) = &mut page.form else {
                    return;
                };
                if form.name.entity_id() != field {
                    return;
                }
                match created {
                    Ok(created) => {
                        let (kind, place) = (form.kind, form.place.clone());
                        page.close_form(window, cx);
                        match kind {
                            DefinitionKind::Arm => cx.open_with_system(&created.path),
                            DefinitionKind::Loop => {
                                page.open_the_new_loop(&name, &place, created.path, window, cx);
                            }
                        }
                    }
                    Err(error) => {
                        form.is_creating = false;
                        form.trouble = Some(labels::cant_create(&error));
                        cx.notify();
                    }
                }
            })
            .ok();
        });
        cx.notify();
    }

    pub(super) fn edit(
        &mut self,
        kind: DefinitionKind,
        name: &str,
        place: &DefinitionPlace,
        window: &mut Window,
        cx: &mut Context<ArmsPage>,
    ) {
        if kind == DefinitionKind::Loop {
            self.open_the_canvas(name, place, window, cx);
            return;
        }
        match place {
            DefinitionPlace::Yours { path } | DefinitionPlace::Repo { path, .. } => {
                cx.open_with_system(path);
            }
            DefinitionPlace::Shipped => self.edit_your_own_copy(kind, name.to_string(), cx),
        }
    }

    fn edit_your_own_copy(
        &mut self,
        kind: DefinitionKind,
        name: String,
        cx: &mut Context<ArmsPage>,
    ) {
        self.trouble = None;
        let params = DefinitionCreateParams {
            kind,
            name: name.clone(),
            place: NewDefinitionPlace::You,
            copy_of: Some(CopyOf {
                name: name.clone(),
                place: DefinitionPlace::Shipped,
            }),
        };
        let creating = self.connection.update(cx, |connection, cx| {
            connection.create_definition(params, cx)
        });
        self.creating = cx.spawn(async move |page, cx| {
            let created = creating.await;
            page.update(cx, |page, cx| {
                match created {
                    Ok(created) => cx.open_with_system(&created.path),
                    Err(error) => page.trouble = Some((kind, name, labels::cant_edit(&error))),
                }
                page.read_again(cx);
                cx.notify();
            })
            .ok();
        });
    }

    pub(super) fn loops_to_copy(&self, cx: &Context<ArmsPage>) -> Vec<Original> {
        let groups = self.loop_groups(cx).into_iter();
        groups
            .flat_map(|group| group.rows)
            .filter(|row| row.read.is_ok())
            .map(|row| Original {
                copy: CopyOf {
                    name: row.name,
                    place: row.place,
                },
                shown_name: row.shown_name,
            })
            .collect()
    }
}
