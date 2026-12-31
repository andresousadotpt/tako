use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    AnyWindowHandle, Context, Entity, EventEmitter, FocusHandle, Pixels, Size, Subscription, Task,
    Window,
};
use gpui_component::input::{
    EditorState, InputEvent, InputState, LineDecorationCollection, TextareaState,
};
use tako_protocol::arm_file::ArmFileList;
use tako_protocol::definition::{CopyOf, DefinitionPlace};
use tako_protocol::loop_change::{LoopEdit, LoopText};
use tako_protocol::loop_file::{LoopEntry, LoopFields, StageRuns};
use tako_protocol::storage::FileError;

use self::file_panel::LitLine;
use self::layout::zoomed;
use self::mistake::line_of;
use self::moving::{HeldArm, Moved};
use crate::connection::{Connection, ConnectionEvent};
use crate::settings_page::menu::ChoiceMenu;

mod arms_bar;
mod changes;
mod editing;
mod file_panel;
#[cfg(test)]
mod for_tests;
pub mod labels;
mod layout;
mod menu;
mod mistake;
mod models;
mod moving;
mod panel;
mod saving;
mod strip;
mod view;
mod words;

const AFTER_YOU_TYPE: Duration = Duration::from_millis(500);
const ZOOM_STEP: f32 = 0.1;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Picked {
    Arm { at: usize, arm: String },
    Entry { at: usize },
}

impl Picked {
    fn at(&self) -> usize {
        match self {
            Picked::Arm { at, .. } | Picked::Entry { at } => *at,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum CanvasEvent {
    Close,
    Copy {
        copy: CopyOf,
        shown_name: String,
    },
    OpenTheArm {
        name: String,
        folder: Option<PathBuf>,
    },
    AskAbout(FileError),
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Zoom {
    Fit,
    At(f32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MenuOf {
    Runs,
    IfItFails,
    AtMost,
    StageOfTheArm,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Pick {
    MoveTo(usize),
    MoveToANewStage,
    Runs(StageRuns),
    GoOn,
    BackTo(String),
    AtMost(u8),
}

struct OpenMenu {
    of: MenuOf,
    picks: Vec<Pick>,
    view: Entity<ChoiceMenu>,
    focus_before: Option<FocusHandle>,
    _events: Subscription,
}

struct NewStage {
    name: Entity<InputState>,
    arm: Option<HeldArm>,
    _events: Subscription,
}

struct Words {
    at: usize,
    field: Entity<TextareaState>,
    _events: Subscription,
}

#[derive(Debug, Clone, PartialEq)]
struct LeftOut {
    edit: LoopEdit,
    before: Option<LoopFields>,
}

#[derive(Debug, Clone, Default, PartialEq)]
struct Shown {
    fields: Option<LoopFields>,
    is_the_file: bool,
}

pub struct LoopCanvas {
    connection: Entity<Connection>,
    window: AnyWindowHandle,
    is_open: bool,
    name: String,
    place: DefinitionPlace,
    repo: String,
    arms: ArmFileList,
    text: Option<LoopText>,
    shown: Shown,
    mistake: Option<FileError>,
    cant_read: Option<String>,
    refused: Option<String>,
    left_out: Option<LeftOut>,
    waiting: VecDeque<LoopEdit>,
    picked: Option<Picked>,
    dragged: Option<HeldArm>,
    moved: Option<Moved>,
    undo: Option<LoopEdit>,
    over: Option<Target>,
    zoom: Zoom,
    area: Size<Pixels>,
    menu: Option<OpenMenu>,
    new_stage: Option<NewStage>,
    words: Option<Words>,
    file: Entity<EditorState>,
    lit: Option<LineDecorationCollection>,
    focus: FocusHandle,
    reading: Task<()>,
    saving: Option<Task<()>>,
    typing: Task<()>,
    _subscriptions: [Subscription; 3],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Target {
    Stage(usize),
    NewStage,
}

impl EventEmitter<CanvasEvent> for LoopCanvas {}

pub struct Opened {
    pub name: String,
    pub place: DefinitionPlace,
    pub repo: String,
    pub arms: ArmFileList,
}

impl LoopCanvas {
    pub fn new(
        connection: Entity<Connection>,
        opened: Opened,
        window: &mut Window,
        cx: &mut Context<LoopCanvas>,
    ) -> LoopCanvas {
        let file = file_panel::text_field(window, cx);
        let subscriptions = [
            cx.observe(&connection, |_, _, cx| cx.notify()),
            cx.subscribe_in(&connection, window, |canvas, _, event, window, cx| {
                if matches!(event, ConnectionEvent::DefinitionsChanged) {
                    canvas.read(window, cx);
                }
            }),
            cx.subscribe_in(&file, window, |canvas, _, event, window, cx| match event {
                InputEvent::Change => canvas.typed(window, cx),
                InputEvent::Blur => canvas.save_the_text(window, cx),
                InputEvent::Focus | InputEvent::PressEnter { .. } => {}
            }),
        ];
        let mut canvas = LoopCanvas {
            connection,
            window: window.window_handle(),
            is_open: true,
            name: opened.name,
            place: opened.place,
            repo: opened.repo,
            arms: opened.arms,
            text: None,
            shown: Shown::default(),
            mistake: None,
            cant_read: None,
            refused: None,
            left_out: None,
            waiting: VecDeque::new(),
            picked: None,
            dragged: None,
            moved: None,
            undo: None,
            over: None,
            zoom: Zoom::Fit,
            area: Size::default(),
            menu: None,
            new_stage: None,
            words: None,
            file,
            lit: None,
            focus: cx.focus_handle(),
            reading: Task::ready(()),
            saving: None,
            typing: Task::ready(()),
            _subscriptions: subscriptions,
        };
        canvas.read(window, cx);
        canvas
    }

    pub fn set_arms(&mut self, arms: ArmFileList, cx: &mut Context<LoopCanvas>) {
        self.arms = arms;
        self.look_for_a_mistake(cx);
        cx.notify();
    }

    pub fn leave(&mut self, cx: &mut Context<LoopCanvas>) {
        self.is_open = false;
        self.in_the_window(cx, |canvas, window, cx| {
            canvas.save_the_words(window, cx);
            canvas.save_the_text(window, cx);
        });
    }

    fn is_shipped(&self) -> bool {
        self.place == DefinitionPlace::Shipped
    }

    fn can_change(&self, cx: &Context<LoopCanvas>) -> bool {
        !self.is_shipped() && self.shown.is_the_file && self.unsaved_text(cx).is_none()
    }

    fn folder(&self) -> Option<&Path> {
        match &self.place {
            DefinitionPlace::Repo { folder, .. } => Some(folder),
            DefinitionPlace::Yours { .. } | DefinitionPlace::Shipped => None,
        }
    }

    fn fields(&self) -> Option<LoopFields> {
        let start = self.shown.fields.clone()?;
        let changes = self.waiting.iter().flat_map(changes::changes_in);
        Some(changes.fold(start, |fields, change| {
            change.applied_to(&fields).unwrap_or(fields)
        }))
    }

    fn forget_what_is_gone(&mut self, window: &mut Window, cx: &mut Context<LoopCanvas>) {
        let fields = self.fields();
        let is_there = |picked: &Picked| {
            let entry = fields.as_ref()?.entries.get(picked.at())?;
            match (picked, entry) {
                (Picked::Arm { arm, .. }, LoopEntry::Stage(stage)) => {
                    stage.arms.contains(arm).then_some(())
                }
                (Picked::Arm { .. }, _) => None,
                (Picked::Entry { .. }, _) => Some(()),
            }
        };
        if self
            .picked
            .as_ref()
            .is_some_and(|picked| is_there(picked).is_none())
        {
            self.picked = None;
        }
        self.make_the_words(window, cx);
    }

    fn pick(&mut self, picked: Option<Picked>, window: &mut Window, cx: &mut Context<LoopCanvas>) {
        self.save_the_words(window, cx);
        self.picked = picked;
        self.moved = None;
        self.words = None;
        self.menu = None;
        self.make_the_words(window, cx);
        self.light_up(cx);
        self.focus.focus(window, cx);
        cx.notify();
    }

    fn light_up(&mut self, cx: &mut Context<LoopCanvas>) {
        if let Some(lit) = self.lit.take() {
            lit.dispose(cx);
        }
        let mistake = self.mistake.as_ref().and_then(|mistake| mistake.line);
        let picked = self.text.as_ref().zip(self.lit_part());
        let line = match mistake {
            Some(line) => Some(LitLine::mistake(line as usize)),
            None => picked
                .and_then(|(text, picked)| line_of(text, picked))
                .map(LitLine::picked),
        };
        if let Some(line) = line {
            let lit = self.file.update(cx, |file, cx| {
                file.create_line_decorations_collection(Rc::new(line), cx)
            });
            self.lit = Some(lit);
        }
    }

    fn zoom_by(&mut self, by: f32, shown: f32, cx: &mut Context<LoopCanvas>) {
        self.zoom = Zoom::At(zoomed(shown, by));
        cx.notify();
    }
}
