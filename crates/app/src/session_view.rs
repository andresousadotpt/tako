use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui::prelude::FluentBuilder;
use gpui::{
    Anchor, AnyElement, App, AppContext, Context, Div, Entity, EventEmitter, FocusHandle,
    InteractiveElement, IntoElement, KeyBinding, ParentElement, PathPromptOptions, Pixels, Point,
    Render, StatefulInteractiveElement, StyleRefinement, Styled, Subscription, Task, WeakEntity,
    Window, actions, div, px,
};
use gpui_base::ElementExt;
use gpui_component::input::{Escape, InputEvent, TextareaState};
use gpui_component::message_scroller::{MessageScroller, MessageScrollerState};
use gpui_component::select::{SelectEvent, SelectState};
use jiff::tz::TimeZone;
use tako_app::live_sessions::{Ending, History, LiveSession};
use tako_protocol::agent::{Agent, AgentSource, AgentState, PermissionMode, shown_name};
use tako_protocol::arm::{ArmId, ArmStartParams, ArmStartResult};
use tako_protocol::ask::{ErrorSource, FirstMessage, ShownError};
use tako_protocol::learning_session::Learn;
use tako_protocol::mode::{ArmModeOutcome, SessionSetModeResult};
use tako_protocol::model::ModelSetting;
use tako_protocol::permission::{PermissionAsked, PermissionId};
use tako_protocol::repo_or_folder::RepoOrFolder;
use tako_protocol::rule::{PermissionRuleChangeParams, RuleList, RuleScope};
use tako_protocol::session::{ArmState, SessionInfo};
use tako_protocol::task::{Plan, PlanState, Task as TaskOfYours};
use tako_protocol::trust::TrustPlace;
use tako_protocol::types::SessionId;
use tako_protocol::{CallError, code};
use tako_terminal::visible_lines;

use crate::activity::{self, ActionsCount, FreeRoom, ShowTurn};
use crate::arm_card::{self, CardState};
use crate::arm_chip::{self, ChipState};
use crate::clear_card::ClearCard;
use crate::compare_card::{AskedTheArm, CompareCards};
use crate::composer;
use crate::connection::{Connection, ConnectionEvent, note_changed_agent};
use crate::debt_reminder::DebtReminder;
use crate::editor::language_server::card::ReviewRepoTrust;
use crate::editor::open_files::OpenFile;
use crate::editor::view::{CameToTheFront, EditorView, OpenInEditor};
use crate::explain_card::{ExplainCard, GoesOn, how_it_ended};
use crate::flash_round::{BackToTheComposer, FlashRound, QuietMoment};
use crate::guess_card::GuessCard;
use crate::keep_rule::KeepRule;
use crate::keep_rule::selection_menu::SelectionMenu;
use crate::labels::notes::asks_to_save_the_answer;
use crate::labels::pull_request_story::ASK_ABOUT_IT;
use crate::labels::{self, Composer};
use crate::learning_session::PickAnother;
use crate::learning_session::cards::LearningCards;
use crate::link_state::LinkState;
use crate::loop_run::LoopRunCard;
use crate::loop_run::in_view::{self, StripInView};
use crate::message_card::{self, MessageCardState};
use crate::mode_picker::{self, ModeOption};
use crate::model_picker::Picker;
use crate::open_in_terminal::TerminalBox;
use crate::palette::registry::OpenCode;
use crate::parts::tabs::{tab, tab_bar};
use crate::parts::unsaved_dot::unsaved_dot;
use crate::permission_prompt::PromptState;
use crate::permission_prompt::{self, Choices, Prompt, RuleEditor};
use crate::pick_a_loop::LoopMenu;
use crate::pick_a_loop::cant_start::CantStart;
use crate::plan_card::PlanCard;
use crate::pull_requests::Offer;
use crate::pull_requests::after_merge_view::AfterMergeView;
use crate::pull_requests::review_card::ReviewCard;
use crate::pull_requests::summary::SummaryView;
use crate::retro_card::RetroCard;
use crate::session_header::{self, StopAll};
use crate::session_view::saved_answers::SavedAnswers;
use crate::side_pane::map::ItsHere;
use crate::side_pane::{PeekAnyway, Place, SaveAsAFolder, SidePane};
use crate::task_controls::TaskControls;
use crate::task_rows::TaskRows;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};
use crate::thread_rows::ThreadRows;
use crate::transcript_view::{ROW_GAP, Rows};
use crate::trust::banner;
use crate::trust::prompt::TrustPrompt;
use crate::trust::round::Round;
use crate::trust::stage::{self, Answer, Scene, Stage};
use crate::{editor, loop_line, terminal_tab};

use self::learning::{asks_what_to_learn, follow_the_cards};
use self::loops::{NotStarted, controls_of};
use self::sign_in::SigningIn;

mod clear_card;
mod composer_card;
mod debt_reminder;
mod flash_round;
mod kept_rules;
pub mod learning;
mod loops;
mod new_arm;
pub mod saved_answers;
mod sign_in;
mod top_bar;
mod your_part;

pub const THREAD_WIDTH: f32 = 600.;
const SIDE_PANE_WIDTH: f32 = 580.;
const NARROW_WINDOW: f32 = 1_180.;
const KEY_CONTEXT: &str = "SessionView";
const TEXT_INPUT: &str = "Input";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    Arm(ArmId),
    NewArm,
}

#[derive(Default, PartialEq)]
struct Tail {
    entries: usize,
    waits: bool,
    endings: Vec<Ending>,
    ask_error: Option<String>,
    arms: Vec<ArmId>,
}

enum Listener {
    Writer(ArmId),
    Nobody(String),
}

struct Shown {
    arm: Option<ArmId>,
    task: Option<TaskOfYours>,
    task_rows: TaskRows,
    rows: usize,
    revision: u64,
    tail: Tail,
}

struct RowsNow {
    arm: Option<ArmId>,
    task: Option<TaskOfYours>,
    task_rows: TaskRows,
    rows: usize,
    revision: u64,
    changed: Vec<usize>,
    tail: Tail,
}

#[derive(Clone)]
pub struct AskAnAgent {
    pub source: ErrorSource,
    pub shown: ShownError,
    pub folder: Option<PathBuf>,
}

pub struct StartWith {
    pub folders: Vec<PathBuf>,
    pub prompt: String,
}

impl EventEmitter<AskAnAgent> for SessionView {}
impl EventEmitter<SaveAsAFolder> for SessionView {}
impl EventEmitter<StartWith> for SessionView {}

struct TurnToShow {
    arm: ArmId,
    turns_after: usize,
}

pub struct SessionView {
    connection: Entity<Connection>,
    side_pane: Entity<SidePane>,
    terminal_box: Entity<TerminalBox>,
    editor: Entity<EditorView>,
    plan_card: Entity<PlanCard>,
    loop_run: Entity<LoopRunCard>,
    strip_in_view: Entity<StripInView>,
    compare_cards: Entity<CompareCards>,
    guess_card: Entity<GuessCard>,
    explain_card: Entity<ExplainCard>,
    learning: LearningCards,
    flash_round: Entity<FlashRound>,
    clear_card: Entity<ClearCard>,
    debt_reminder: Entity<DebtReminder>,
    composer_is_drawn: bool,
    composer_keeps_the_focus: bool,
    retro_card: Entity<RetroCard>,
    keep_rule: Entity<KeepRule>,
    rows_of_the_card: Option<Range<usize>>,
    hid_the_answer: bool,
    selection_menu: Entity<SelectionMenu>,
    summary: Entity<SummaryView>,
    after_merge: Entity<AfterMergeView>,
    review_card: Entity<ReviewCard>,
    task_controls: TaskControls,
    loop_menu: Entity<LoopMenu>,
    cant_start: Option<CantStart>,
    session: Option<SessionId>,
    loaded: Option<(SessionId, u64)>,
    load_error: Option<String>,
    agents: Vec<Agent>,
    picked: Option<Target>,
    turn_to_show: Option<TurnToShow>,
    room_for_the_count: FreeRoom,
    composer: Entity<TextareaState>,
    composer_session: Option<SessionId>,
    unsent: BTreeMap<SessionId, String>,
    placeholder: String,
    composer_error: Option<String>,
    saved_answers: SavedAnswers,
    sending: bool,
    answering: BTreeSet<PermissionId>,
    editors: BTreeMap<PermissionId, RuleEditor>,
    prompt_states: BTreeMap<PermissionId, PromptState>,
    history_error: Option<(ArmId, String)>,
    open_entries: BTreeSet<usize>,
    scroller: Entity<MessageScrollerState>,
    shown: Option<Shown>,
    mode_select: Entity<SelectState<Vec<ModeOption>>>,
    mode_options: Vec<ModeOption>,
    setting_mode: Option<PermissionMode>,
    mode_outcomes: BTreeMap<ArmId, ArmModeOutcome>,
    branches: BTreeMap<PathBuf, String>,
    branches_read_for: Option<(u64, Vec<PathBuf>)>,
    setting_model: bool,
    model_error: Option<String>,
    stopping: BTreeSet<ArmId>,
    stopping_all: bool,
    asking_to_stop_all: bool,
    adding_folder: bool,
    header_error: Option<String>,
    signing_in: Option<SigningIn>,
    ask_error: Option<(ErrorSource, String)>,
    focused_notes: bool,
    message_card: MessageCardState,
    card: CardState,
    trust_prompt: Entity<TrustPrompt>,
    trust_round: Round,
    _subscriptions: Vec<Subscription>,
}

actions!(session, [StartPlan, LeaveTheEmptyComposer]);

pub fn bind_keys(cx: &mut App) {
    let typing_to_an_arm = format!("{KEY_CONTEXT} > {} > {TEXT_INPUT}", composer::KEY_CONTEXT);
    cx.bind_keys([
        KeyBinding::new("cmd-enter", StartPlan, Some(KEY_CONTEXT)),
        KeyBinding::new("tab", LeaveTheEmptyComposer, Some(&typing_to_an_arm)),
    ]);
}

type StartingArm = Task<Result<ArmStartResult, CallError>>;

impl SessionView {
    pub fn new(
        connection: Entity<Connection>,
        window: &mut Window,
        cx: &mut Context<SessionView>,
    ) -> SessionView {
        let composer = cx.new(|cx| composer::text_state(window, cx));
        let scroller = cx.new(|cx| MessageScrollerState::new(0, cx));
        let mode_options = mode_picker::header_modes(&[], None);
        let mode_select = cx.new(|cx| SelectState::new(mode_options.clone(), None, window, cx));
        let side_pane = cx.new(|cx| SidePane::new(connection.clone(), cx));
        let story = side_pane.read(cx).story().clone();
        let blank_card = story.read(cx).blank_card().clone();
        let editor = cx.new(|cx| EditorView::new(connection.clone(), window, cx));
        let pull_request_story = side_pane.read(cx).pull_request_story().clone();
        let terminal = side_pane.read(cx).terminal().clone();
        let terminal_box = cx.new(|cx| TerminalBox::new(connection.clone(), terminal.clone(), cx));
        let trust_prompt = cx.new(|_| TrustPrompt::new(connection.clone()));
        let plan_card = cx.new(|_| PlanCard::new(connection.clone()));
        let this = cx.weak_entity();
        let loop_run = cx.new(|cx| LoopRunCard::new(connection.clone(), this.clone(), window, cx));
        let strip_in_view = cx.new(|cx| StripInView::new(loop_run.clone(), this, cx));
        let loop_menu = cx.new(|_| LoopMenu::new(connection.clone()));
        let task_controls = controls_of(&loop_menu, cx);
        side_pane.update(cx, |pane, cx| pane.connect(task_controls.clone(), cx));
        plan_card.update(cx, |card, cx| card.connect(task_controls.clone(), cx));
        let compare_cards = cx.new(|_| CompareCards::new(connection.clone(), side_pane.clone()));
        let guess_card = cx.new(|cx| GuessCard::new(connection.clone(), cx));
        let retro_card = cx.new(|_| RetroCard::new(connection.clone()));
        let explain_card = cx.new(|cx| ExplainCard::new(connection.clone(), cx));
        let learning = LearningCards::new(&connection, window, cx);
        let flash_round = cx.new(|cx| FlashRound::new(connection.clone(), cx));
        let clear_card = cx.new(|_| ClearCard::new(connection.clone()));
        let debt_reminder = cx.new(|_| DebtReminder::new(connection.clone()));
        let keep_rule = cx.new(|_| KeepRule::new(connection.clone()));
        let selection_menu = cx.new(|_| SelectionMenu::default());
        let summary = cx.new(|cx| SummaryView::new(connection.clone(), window, cx));
        let after_merge = cx.new(|cx| AfterMergeView::new(connection.clone(), cx));
        let review_card = cx.new(|cx| ReviewCard::new(connection.clone(), side_pane.clone(), cx));
        let activity = side_pane.read(cx).activity().clone();
        let of_the_lesson = follow_the_cards(&learning, window, cx);
        let pick_another = |view: &mut SessionView, window: &mut Window, cx: &mut Context<_>| {
            view.opens_the_pick(None, window, cx)
        };
        let mut subscriptions = vec![
            cx.subscribe_in(
                &loop_run,
                window,
                move |view, _, _: &PickAnother, window, cx| pick_another(view, window, cx),
            ),
            cx.subscribe_in(
                &plan_card,
                window,
                move |view, _, _: &PickAnother, window, cx| pick_another(view, window, cx),
            ),
            cx.observe(&guess_card, |_, _, cx| cx.notify()),
            cx.observe(&explain_card, |view, _, cx| {
                if view.teaches_you(cx) {
                    view.remeasure_the_task(cx);
                }
                cx.notify();
            }),
            cx.observe(&flash_round, |_, _, cx| cx.notify()),
            cx.observe(&clear_card, |_, _, cx| cx.notify()),
            cx.observe(&debt_reminder, |view, _, cx| {
                view.sync_scroller(cx);
                cx.notify();
            }),
            cx.subscribe_in(
                &editor,
                window,
                |view, _, _: &CameToTheFront, window, cx| {
                    view.clear_card
                        .update(cx, |card, cx| card.takes_the_focus_back(window, cx))
                },
            ),
            cx.subscribe_in(
                &flash_round,
                window,
                |view, _, _: &QuietMoment, window, cx| view.asks_for_a_flash_round(window, cx),
            ),
            cx.subscribe_in(
                &flash_round,
                window,
                |view, _, _: &BackToTheComposer, window, cx| view.focus_the_composer(window, cx),
            ),
            cx.observe(&blank_card, |view, _, cx| view.remeasure_the_task(cx)),
            cx.observe(&retro_card, |view, _, cx| view.remeasure_the_task(cx)),
            cx.subscribe(&explain_card, |view, _, goes_on: &GoesOn, cx| {
                view.goes_on_with(goes_on.0, cx)
            }),
            cx.subscribe_in(
                &explain_card,
                window,
                |view, _, file: &OpenInEditor, window, cx| view.open_file(file.clone(), window, cx),
            ),
            cx.subscribe(&side_pane, |view, _, _: &PeekAnyway, cx| {
                view.guess_card.update(cx, |card, cx| card.peek(cx));
            }),
            cx.subscribe(&side_pane, |view, _, here: &ItsHere, cx| {
                view.answers_the_hop(here.0, cx)
            }),
            cx.observe(&keep_rule, |view, _, cx| view.remeasure_the_card(cx)),
            cx.subscribe(&keep_rule, |_, _, ask: &AskAnAgent, cx| {
                cx.emit(ask.clone())
            }),
            cx.subscribe_in(&selection_menu, window, SessionView::keep_this),
            cx.observe(&summary, |view, _, cx| view.remeasure_the_task(cx)),
            cx.observe(&after_merge, |view, _, cx| view.remeasure_the_task(cx)),
            cx.subscribe(&review_card, |_, _, ask: &AskAnAgent, cx| {
                cx.emit(ask.clone())
            }),
            cx.observe(&plan_card, |view, _, cx| view.remeasure_the_task(cx)),
            cx.observe(&loop_menu, |view, _, cx| {
                view.side_pane.update(cx, |_, cx| cx.notify());
                cx.notify();
            }),
            cx.subscribe_in(&loop_menu, window, SessionView::loop_menu_did),
            cx.observe(&loop_run, |view, _, cx| view.remeasure_the_task(cx)),
            cx.observe(&compare_cards, |view, _, cx| view.remeasure_the_task(cx)),
            cx.subscribe(&compare_cards, |view, _, asked: &AskedTheArm, cx| {
                view.pick(Target::Arm(asked.0.clone()), cx);
            }),
            cx.observe(&terminal_box, |_, _, cx| cx.notify()),
            cx.subscribe(&terminal_box, |_, _, ask: &AskAnAgent, cx| {
                cx.emit(ask.clone())
            }),
            cx.observe(&connection, |view, _, cx| view.sync(cx)),
            cx.subscribe(&connection, |view, _, event, cx| {
                let mut agents = view.agents.clone();
                note_changed_agent(&mut agents, event);
                view.set_agents(agents, cx);
                if let ConnectionEvent::TerminalExited(terminal, exit) = event {
                    view.terminal_exited(terminal, *exit, cx);
                }
                cx.notify();
            }),
            cx.observe(&side_pane, |_, _, cx| cx.notify()),
            cx.subscribe(&side_pane, |_, _, save: &SaveAsAFolder, cx| {
                cx.emit(SaveAsAFolder(save.0.clone()))
            }),
            cx.subscribe(&activity, |view, _, turn, cx| view.show_turn(turn, cx)),
            cx.observe(&editor, |_, _, cx| cx.notify()),
            cx.subscribe(&story, |_, _, ask: &AskAnAgent, cx| cx.emit(ask.clone())),
            cx.subscribe(&pull_request_story, |_, _, ask: &AskAnAgent, cx| {
                cx.emit(ask.clone())
            }),
            cx.subscribe(&editor, |_, _, ask: &AskAnAgent, cx| cx.emit(ask.clone())),
            cx.subscribe(&editor, |view, _, review: &ReviewRepoTrust, cx| {
                view.review_the_repo(review, cx)
            }),
            cx.subscribe_in(
                &story,
                window,
                |view, _, file: &OpenInEditor, window, cx| view.open_file(file.clone(), window, cx),
            ),
            cx.subscribe_in(
                &side_pane,
                window,
                |view, _, file: &OpenInEditor, window, cx| view.open_file(file.clone(), window, cx),
            ),
            cx.subscribe(&terminal, |_, _, ask: &AskAnAgent, cx| cx.emit(ask.clone())),
            cx.subscribe_in(
                &composer,
                window,
                |view, composer, event, window, cx| match event {
                    InputEvent::PressEnter {
                        shift: false,
                        secondary,
                    } => view.enter_pressed(*secondary, window, cx),
                    InputEvent::Change if !composer.read(cx).value().is_empty() => view
                        .keep_rule
                        .update(cx, |keep, cx| keep.you_go_on_typing(cx)),
                    _ => {}
                },
            ),
            cx.subscribe(&mode_select, |view, _, event, cx| {
                let SelectEvent::Confirm(Some(mode)) = event else {
                    return;
                };
                view.pick_mode(*mode, cx);
            }),
        ];
        subscriptions.extend(of_the_lesson);
        SessionView {
            connection,
            side_pane,
            terminal_box,
            editor,
            plan_card,
            loop_run,
            strip_in_view,
            compare_cards,
            guess_card,
            explain_card,
            learning,
            flash_round,
            clear_card,
            debt_reminder,
            composer_is_drawn: false,
            composer_keeps_the_focus: false,
            retro_card,
            keep_rule,
            rows_of_the_card: None,
            hid_the_answer: false,
            selection_menu,
            summary,
            after_merge,
            review_card,
            task_controls,
            loop_menu,
            cant_start: None,
            session: None,
            loaded: None,
            load_error: None,
            agents: Vec::new(),
            picked: None,
            turn_to_show: None,
            room_for_the_count: FreeRoom::default(),
            composer,
            composer_session: None,
            unsent: BTreeMap::new(),
            placeholder: labels::NEW_ARM_PLACEHOLDER.to_string(),
            composer_error: None,
            saved_answers: SavedAnswers::default(),
            sending: false,
            answering: BTreeSet::new(),
            editors: BTreeMap::new(),
            prompt_states: BTreeMap::new(),
            history_error: None,
            open_entries: BTreeSet::new(),
            scroller,
            shown: None,
            mode_select,
            mode_options,
            setting_mode: None,
            mode_outcomes: BTreeMap::new(),
            branches: BTreeMap::new(),
            branches_read_for: None,
            setting_model: false,
            model_error: None,
            stopping: BTreeSet::new(),
            stopping_all: false,
            asking_to_stop_all: false,
            adding_folder: false,
            header_error: None,
            signing_in: None,
            ask_error: None,
            focused_notes: false,
            message_card: MessageCardState::default(),
            card: CardState::default(),
            trust_prompt,
            trust_round: Round::default(),
            _subscriptions: subscriptions,
        }
    }

    pub fn leave(&mut self, cx: &mut Context<SessionView>) {
        self.flash_round
            .update(cx, |round, cx| round.you_look_at(None, false, cx));
        self.learning.show(None, cx);
        self.clear_card.update(cx, |card, cx| card.show(None, cx));
        self.debt_reminder
            .update(cx, |reminder, cx| reminder.show(None, cx));
        self.side_pane.update(cx, |pane, cx| pane.show(None, cx));
        self.editor.update(cx, |editor, cx| editor.show(None, cx));
        self.plan_card.update(cx, |card, cx| card.show(None, cx));
        self.loop_run.update(cx, |card, cx| card.show(None, cx));
        self.loop_menu.update(cx, |menu, cx| menu.show(None, cx));
        self.compare_cards
            .update(cx, |cards, cx| cards.show(None, cx));
        self.summary
            .update(cx, |summary, cx| summary.show(None, cx));
        self.after_merge.update(cx, |rows, cx| rows.show(None, cx));
        self.review_card.update(cx, |card, cx| card.show(None, cx));
        self.terminal_box
            .update(cx, |terminal_box, cx| terminal_box.show_session(None, cx));
    }

    pub fn editor(&self) -> &Entity<EditorView> {
        &self.editor
    }

    pub fn retro_card(&self) -> &Entity<RetroCard> {
        &self.retro_card
    }

    pub fn compare_cards(&self) -> &Entity<CompareCards> {
        &self.compare_cards
    }

    pub fn summary(&self) -> &Entity<SummaryView> {
        &self.summary
    }

    pub fn after_merge(&self) -> &Entity<AfterMergeView> {
        &self.after_merge
    }

    fn take_the_offer(&mut self, offer: Offer, cx: &mut Context<SessionView>) {
        let card = &self.explain_card;
        if !card.update(cx, |card, cx| card.comes_before(offer, cx)) {
            self.goes_on_with(offer, cx);
        }
    }

    pub fn how_the_explain_ended(&self, cx: &App) -> Option<AnyElement> {
        if self.teaches_you(cx) {
            return self.how_the_lesson_ended(cx);
        }
        let explain = self.task(cx)?.explain.as_ref()?;
        let button = self
            .live(cx)
            .and_then(|live| self.push_label(live.info(), cx))
            .map(|button| labels::explain::goes_on(&button));
        how_it_ended(explain, button, cx)
    }

    fn goes_on_with(&mut self, offer: Offer, cx: &mut Context<SessionView>) {
        if let Some(session) = self.session.clone() {
            self.connection.update(cx, |connection, cx| match offer {
                Offer::OpenMorePrs(_) => connection.open_more_prs(session, cx),
                Offer::OpenPrs | Offer::PushChanges => connection.review_the_push(session, cx),
            });
        }
    }

    fn task_rows(&self, cx: &App) -> TaskRows {
        TaskRows::of(self.task(cx))
            .with_only_reads(self.why_arms_only_read(cx))
            .with_the_debt_reminder(self.reminds_you_of_debt(cx))
            .with_the_summary(self.summary.read(cx).is_shown(cx))
            .with_a_merge(!self.after_merge.read(cx).shown(cx).is_empty())
    }

    fn why_arms_only_read(&self, cx: &App) -> Option<String> {
        let info = self.live(cx)?.info();
        let only_reads = info.only_reads.as_ref()?;
        only_reads.sentence(env::home_dir().as_deref(), info.scratch.as_deref())
    }

    #[cfg(test)]
    pub fn review_card(&self) -> &Entity<ReviewCard> {
        &self.review_card
    }

    pub fn push_trouble(&self, cx: &App) -> Option<String> {
        let session = self.session.as_ref()?;
        let flow = self.connection.read(cx).push_flow(session)?;
        let asked = self.ask_error.as_ref().filter(|(source, _)| {
            matches!(source, ErrorSource::Push { session: failed, .. } if failed == session)
        });
        asked
            .map(|(_, error)| error.clone())
            .or_else(|| flow.trouble().map(str::to_string))
    }

    #[cfg(test)]
    pub fn flash_round(&self) -> &Entity<FlashRound> {
        &self.flash_round
    }

    pub fn loop_run(&self) -> &Entity<LoopRunCard> {
        &self.loop_run
    }

    pub fn plan_card(&self) -> &Entity<PlanCard> {
        &self.plan_card
    }

    #[cfg(test)]
    pub fn connect_the_task(&mut self, controls: TaskControls, cx: &mut Context<SessionView>) {
        self.task_controls = controls.clone();
        self.side_pane
            .update(cx, |pane, cx| pane.connect(controls.clone(), cx));
        self.plan_card
            .update(cx, |card, cx| card.connect(controls, cx));
        cx.notify();
    }

    pub fn loop_line(&self, cx: &App) -> Option<AnyElement> {
        Some(loop_line::render(self.plan(cx)?, &self.task_controls, cx))
    }

    fn task<'a>(&self, cx: &'a App) -> Option<&'a TaskOfYours> {
        self.live(cx)?.info().task.as_ref()
    }

    fn plan<'a>(&self, cx: &'a App) -> Option<&'a Plan> {
        self.task(cx)?.plan.as_ref()
    }

    fn listener(&self, cx: &App) -> Option<Listener> {
        let waiting = self
            .plan(cx)
            .filter(|plan| plan.state == PlanState::Waiting)?;
        let Some(by) = &waiting.by else {
            return Some(Listener::Nobody(labels::task::GO_OR_ADD_A_STEP.to_string()));
        };
        let runs = self
            .live(cx)
            .and_then(|live| live.arm_info(&by.arm))
            .is_some_and(|info| info.state.is_live());
        Some(if runs {
            Listener::Writer(by.arm.clone())
        } else {
            Listener::Nobody(labels::task::arm_has_stopped(&by.name))
        })
    }

    fn composer_target(&self, cx: &App) -> Option<Target> {
        match self.listener(cx) {
            Some(Listener::Writer(arm)) => Some(Target::Arm(arm)),
            Some(Listener::Nobody(_)) => None,
            None => Some(self.target(cx)),
        }
    }

    fn plan_waits(&self, cx: &App) -> bool {
        self.plan(cx)
            .is_some_and(|plan| plan.state == PlanState::Waiting)
    }

    pub fn scroll_to_the_strip(&mut self, cx: &mut Context<SessionView>) {
        if let Some(row) = self.task_rows(cx).strip_row() {
            self.scroller
                .update(cx, |scroller, cx| scroller.scroll_to_item(row, cx));
            cx.notify();
        }
    }

    fn remeasure_the_task(&mut self, cx: &mut Context<SessionView>) {
        let Some(shown) = &self.shown else {
            return;
        };
        let first = 0..shown.task_rows.first.len();
        let last = shown.rows - shown.task_rows.last.len()..shown.rows;
        self.scroller.update(cx, |scroller, cx| {
            scroller.remeasure_items(first, cx);
            scroller.remeasure_items(last, cx);
        });
        cx.notify();
    }

    fn enter_pressed(
        &mut self,
        with_command: bool,
        window: &mut Window,
        cx: &mut Context<SessionView>,
    ) {
        let is_empty = self.composer.read(cx).value().trim().is_empty();
        let nothing_to_send = is_empty || self.composer_target(cx).is_none();
        if with_command && nothing_to_send && self.plan_waits(cx) {
            self.plan_card.update(cx, |card, cx| card.go(cx));
        } else if with_command && is_empty && self.loop_run.read(cx).waits_at_a_gate(cx) {
            self.loop_run.update(cx, |card, cx| card.go_on(cx));
        } else {
            self.send(window, cx);
        }
    }

    fn start_the_plan(
        &mut self,
        _: &StartPlan,
        window: &mut Window,
        cx: &mut Context<SessionView>,
    ) {
        self.enter_pressed(true, window, cx);
    }

    pub fn open_file(
        &mut self,
        file: OpenInEditor,
        window: &Window,
        cx: &mut Context<SessionView>,
    ) {
        self.editor
            .update(cx, |editor, cx| editor.open(file, window, cx));
    }

    pub fn show_only_this_file(
        &mut self,
        file: OpenInEditor,
        window: &Window,
        cx: &mut Context<SessionView>,
    ) {
        self.open_file_once_loaded(file, window, cx);
        self.editor.update(cx, |editor, cx| editor.expand(cx));
    }

    pub fn open_file_once_loaded(
        &mut self,
        file: OpenInEditor,
        window: &Window,
        cx: &mut Context<SessionView>,
    ) {
        if self.live(cx).is_some() {
            return self.open_file(file, window, cx);
        }
        let Some(session) = self.session.clone() else {
            return;
        };
        let loading = self.connection.update(cx, |connection, cx| {
            connection.load_session(session.clone(), cx)
        });
        cx.spawn_in(window, async move |view, cx| {
            let loaded = loading.await;
            view.update_in(cx, |view, window, cx| {
                if loaded.is_ok() && view.session.as_ref() == Some(&session) {
                    view.open_file(file, window, cx);
                }
            })
            .ok();
        })
        .detach();
    }

    pub fn shows_the_editor(&self, cx: &App) -> bool {
        self.editor.read(cx).is_open() && self.shows_the_side_pane(cx)
    }

    pub fn open_code(&self, cx: &App) -> Option<OpenCode> {
        let editor = self.editor.read(cx);
        self.shows_the_editor(cx).then(|| editor.open_code(cx))?
    }

    fn shows_the_side_pane(&self, cx: &App) -> bool {
        self.live(cx).is_some()
            && !self.asks_about_the_folder(cx)
            && self.first_message(&self.target(cx), cx).is_none()
    }

    pub fn show(&mut self, session: SessionId, cx: &mut Context<SessionView>) {
        self.learning.show(Some(&session), cx);
        self.clear_card
            .update(cx, |card, cx| card.show(Some(&session), cx));
        self.debt_reminder
            .update(cx, |reminder, cx| reminder.show(Some(&session), cx));
        self.side_pane
            .update(cx, |pane, cx| pane.show(Some(session.clone()), cx));
        self.editor
            .update(cx, |editor, cx| editor.show(Some(session.clone()), cx));
        self.plan_card
            .update(cx, |card, cx| card.show(Some(session.clone()), cx));
        self.loop_run
            .update(cx, |card, cx| card.show(Some(session.clone()), cx));
        self.loop_menu
            .update(cx, |menu, cx| menu.show(Some(session.clone()), cx));
        self.compare_cards
            .update(cx, |cards, cx| cards.show(Some(session.clone()), cx));
        self.summary
            .update(cx, |summary, cx| summary.show(Some(session.clone()), cx));
        self.after_merge
            .update(cx, |rows, cx| rows.show(Some(session.clone()), cx));
        self.review_card
            .update(cx, |card, cx| card.show(Some(session.clone()), cx));
        self.terminal_box.update(cx, |terminal_box, cx| {
            terminal_box.show_session(Some(session.clone()), cx)
        });
        if self.session.as_ref() == Some(&session) {
            return;
        }
        self.session = Some(session);
        self.loaded = None;
        self.load_error = None;
        self.picked = None;
        self.composer_error = None;
        self.saved_answers.forget_what_went_wrong();
        self.cant_start = None;
        self.history_error = None;
        self.editors.clear();
        self.prompt_states.clear();
        self.setting_mode = None;
        self.mode_outcomes.clear();
        self.branches.clear();
        self.branches_read_for = None;
        self.setting_model = false;
        self.model_error = None;
        self.stopping.clear();
        self.stopping_all = false;
        self.asking_to_stop_all = false;
        self.adding_folder = false;
        self.header_error = None;
        self.ask_error = None;
        self.focused_notes = false;
        self.message_card = MessageCardState::default();
        self.card = CardState::default();
        self.trust_round = Round::default();
        self.show_cant_turn_on(None, cx);
        self.sync(cx);
        cx.notify();
    }

    pub fn pick(&mut self, target: Target, cx: &mut Context<SessionView>) {
        self.picked = Some(target);
        self.composer_error = None;
        self.saved_answers.forget_what_went_wrong();
        self.cant_start = None;
        self.sync(cx);
        cx.notify();
    }

    fn show_turn(&mut self, turn: &ShowTurn, cx: &mut Context<SessionView>) {
        self.turn_to_show = turn.turns_after.map(|turns_after| TurnToShow {
            arm: turn.arm.clone(),
            turns_after,
        });
        self.side_pane.update(cx, |pane, cx| pane.open_thread(cx));
        self.pick(Target::Arm(turn.arm.clone()), cx);
    }

    fn scroll_to_the_turn(&mut self, cx: &mut Context<SessionView>) {
        let Some(shown) = &self.shown else {
            return;
        };
        let Some(turn) = self
            .turn_to_show
            .take_if(|turn| shown.arm.as_ref() == Some(&turn.arm))
        else {
            return;
        };
        let thread = self.live(cx).and_then(|live| live.arm(&turn.arm));
        let entry = thread.and_then(|arm| arm.transcript().start_of_turn(turn.turns_after));
        if let Some(entry) = entry {
            let row = shown.task_rows.first.len() + entry;
            self.scroller
                .update(cx, |scroller, cx| scroller.scroll_to_item(row, cx));
        }
    }

    pub fn show_the_activity(&mut self, cx: &mut Context<SessionView>) {
        self.editor
            .update(cx, |editor, cx| editor.go_behind_the_thread(cx));
        self.side_pane
            .update(cx, |pane, cx| pane.show_the_activity(cx));
    }

    pub fn pick_and_open_card(&mut self, arm: ArmId, cx: &mut Context<SessionView>) {
        self.card.set_open(Some(arm.clone()));
        self.pick(Target::Arm(arm), cx);
    }

    pub fn set_card(&mut self, open: Option<ArmId>, cx: &mut Context<SessionView>) {
        self.card.set_open(open);
        cx.notify();
    }

    pub fn pointer_moved(&mut self, position: Point<Pixels>, cx: &mut Context<SessionView>) {
        self.card.pointer_moved(position, cx);
    }

    pub fn pick_mode(&mut self, mode: PermissionMode, cx: &mut Context<SessionView>) {
        let Some(session) = self.session.clone() else {
            return;
        };
        let current = self.live(cx).map(|live| live.info().mode);
        if self.setting_mode.is_some() || current == Some(mode) {
            return;
        }
        self.setting_mode = Some(mode);
        self.header_error = None;
        self.mode_outcomes.clear();
        let setting = self.connection.update(cx, |connection, cx| {
            connection.set_session_mode(session.clone(), mode, cx)
        });
        cx.notify();
        cx.spawn(async move |view, cx| {
            let set = setting.await;
            view.update(cx, |view, cx| view.mode_set(&session, set, cx))
                .ok();
        })
        .detach();
    }

    pub fn pick_model(&mut self, model: Option<ModelSetting>, cx: &mut Context<SessionView>) {
        let Some(session) = self.session.clone() else {
            return;
        };
        let current = self.live(cx).map(|live| live.info().model.clone());
        if self.setting_model || current == Some(model.clone()) {
            return;
        }
        self.setting_model = true;
        self.model_error = None;
        let setting = self.connection.update(cx, |connection, cx| {
            connection.set_session_model(session.clone(), model, cx)
        });
        cx.notify();
        cx.spawn(async move |view, cx| {
            let set = setting.await;
            view.update(cx, |view, cx| {
                if view.session.as_ref() != Some(&session) {
                    return;
                }
                view.setting_model = false;
                view.model_error = set.err().map(|error| error.to_string());
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn set_agents(&mut self, agents: Vec<Agent>, cx: &mut Context<SessionView>) {
        if self.agents != agents {
            self.agents = agents.clone();
            self.side_pane
                .update(cx, |pane, cx| pane.set_agents(agents, cx));
        }
    }

    pub fn refresh_agents(&mut self, cx: &mut Context<SessionView>) {
        let listing = self
            .connection
            .update(cx, |connection, cx| connection.list_agents(cx));
        cx.spawn(async move |view, cx| {
            if let Ok(listed) = listing.await {
                view.update(cx, |view, cx| {
                    view.set_agents(listed.agents, cx);
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
    }

    pub fn side_pane(&self) -> &Entity<SidePane> {
        &self.side_pane
    }

    #[cfg(test)]
    pub fn model_button_label(&self, cx: &gpui::App) -> Option<String> {
        let session = self.session.as_ref()?;
        let connection = self.connection.read(cx);
        let info = connection.live_sessions().session(session)?.info();
        Some(self.model_picker(info, connection.your_model()).label)
    }

    #[cfg(test)]
    pub fn chip_model_label(&self, arm: &ArmId, cx: &gpui::App) -> Option<String> {
        let session = self.session.as_ref()?;
        let connection = self.connection.read(cx);
        let info = connection.live_sessions().session(session)?.arm_info(arm)?;
        info.model
            .as_ref()
            .map(|model| labels::model_label(model, &self.agents))
    }

    fn model_picker(&self, info: &SessionInfo, your_model: Option<&ModelSetting>) -> Picker {
        let session_model = info.model.as_ref();
        let agent = agent_for_new_arm(session_model, your_model, &self.agents);
        Picker {
            busy: self.setting_model,
            ..Picker::of(
                session_model,
                your_model,
                agent.as_deref(),
                &self.agents,
                &info.arms,
            )
        }
    }

    #[cfg(test)]
    pub fn chip_state(&self, arm: &ArmId, cx: &gpui::App) -> Option<String> {
        let session = self.session.as_ref()?;
        let live = self.connection.read(cx).live_sessions().session(session)?;
        let info = live.arm_info(arm)?;
        if live.starting(arm).is_some() {
            return Some(labels::STARTING_AGAIN.to_string());
        }
        Some(labels::chip_state(
            info,
            self.stopping.contains(arm),
            shown_name(&self.agents, &info.agent),
            &jiff::tz::TimeZone::UTC,
        ))
    }

    #[cfg(test)]
    pub fn say(&mut self, text: &str, window: &mut Window, cx: &mut Context<SessionView>) {
        self.composer.update(cx, |composer, cx| {
            composer.set_value(text.to_string(), window, cx)
        });
        self.send(window, cx);
    }

    #[cfg(test)]
    pub fn picked(&self) -> Option<&Target> {
        self.picked.as_ref()
    }

    #[cfg(test)]
    pub fn composer_of(&self, arm: &ArmId, cx: &gpui::App) -> Option<Composer> {
        let session = self.session.as_ref()?;
        let live = self.connection.read(cx).live_sessions().session(session)?;
        live.arm_info(arm).map(Composer::of)
    }

    #[cfg(test)]
    pub fn composer_placeholder(&self) -> &str {
        &self.placeholder
    }

    #[cfg(test)]
    pub fn composer_text(&self, cx: &gpui::App) -> String {
        self.composer.read(cx).value().to_string()
    }

    #[cfg(test)]
    pub fn shown_mode(&self, cx: &gpui::App) -> Option<PermissionMode> {
        self.mode_select.read(cx).selected_value().copied()
    }

    #[cfg(test)]
    pub fn chip_mode_note(&self, arm: &ArmId, cx: &gpui::App) -> Option<String> {
        let session = self.session.as_ref()?;
        let connection = self.connection.read(cx);
        let info = connection.live_sessions().session(session)?.arm_info(arm)?;
        labels::mode_note(info, self.mode_outcomes.get(arm))
    }

    fn mode_set(
        &mut self,
        session: &SessionId,
        set: Result<SessionSetModeResult, CallError>,
        cx: &mut Context<SessionView>,
    ) {
        if self.session.as_ref() != Some(session) {
            return;
        }
        self.setting_mode = None;
        match set {
            Ok(set) => {
                self.mode_outcomes = set
                    .arms
                    .into_iter()
                    .map(|outcome| (outcome.arm.clone(), outcome))
                    .collect();
            }
            Err(error) => self.header_error = Some(error.to_string()),
        }
        cx.notify();
    }

    fn next_agent(&self, info: &SessionInfo, cx: &App) -> Option<&Agent> {
        let your_model = self.connection.read(cx).your_model();
        let name = agent_for_new_arm(info.model.as_ref(), your_model, &self.agents)?;
        self.agents.iter().find(|agent| agent.name == name)
    }

    pub fn why_a_mode_isnt_offered(&self, cx: &App) -> String {
        if let Some(why) = self.why_arms_only_read(cx) {
            return why;
        }
        self.live(cx)
            .map(|live| {
                let info = live.info();
                mode_picker::why_not_offered(&info.arms, self.next_agent(info, cx))
            })
            .unwrap_or_default()
    }

    fn sync_mode_picker(
        &mut self,
        info: Option<&SessionInfo>,
        window: &mut Window,
        cx: &mut Context<SessionView>,
    ) {
        let Some(info) = info else {
            return;
        };
        let options = if info.only_reads.is_some() {
            mode_picker::only_read()
        } else {
            mode_picker::header_modes(&info.arms, self.next_agent(info, cx))
        };
        let shown = self.setting_mode.unwrap_or(info.mode);
        let changed = self.mode_options != options;
        let moved = self.mode_select.read(cx).selected_value() != Some(&shown);
        if changed {
            self.mode_options = options.clone();
        }
        if changed || moved {
            self.mode_select.update(cx, |select, cx| {
                if changed {
                    select.set_items(options, window, cx);
                }
                select.set_selected_value(&shown, window, cx);
            });
        }
    }

    pub fn cancel(&mut self, arm: ArmId, cx: &mut Context<SessionView>) {
        let canceling = self
            .connection
            .update(cx, |connection, cx| connection.cancel_arm(arm, cx));
        cx.spawn(async move |view, cx| {
            if let Err(error) = canceling.await {
                view.update(cx, |view, cx| view.show_error(&error, cx)).ok();
            }
        })
        .detach();
    }

    pub fn stop_arm(&mut self, arm: ArmId, cx: &mut Context<SessionView>) {
        let Some(session) = self.session.clone() else {
            return;
        };
        if !self.stopping.insert(arm.clone()) {
            return;
        }
        self.header_error = None;
        let stopping = self
            .connection
            .update(cx, |connection, cx| connection.stop_arm(arm.clone(), cx));
        cx.notify();
        cx.spawn(async move |view, cx| {
            let stopped = stopping.await.map(|_| ());
            view.update(cx, |view, cx| view.stopped(&session, &[arm], stopped, cx))
                .ok();
        })
        .detach();
    }

    pub fn attach(&mut self, arm: ArmId, window: &mut Window, cx: &mut Context<SessionView>) {
        self.set_card(None, cx);
        self.terminal_box.update(cx, |terminal_box, cx| {
            terminal_box.open(Some(arm), window, cx)
        });
    }

    pub fn show_the_terminal_of(
        &mut self,
        arm: &ArmId,
        window: &mut Window,
        cx: &mut Context<SessionView>,
    ) {
        self.set_card(None, cx);
        self.terminal_box.update(cx, |terminal_box, cx| {
            terminal_box.show_the_terminal_of(arm, window, cx)
        });
    }

    pub fn terminal_box(&self) -> &Entity<TerminalBox> {
        &self.terminal_box
    }

    pub fn has_an_arm(&self, cx: &App) -> bool {
        self.live(cx)
            .is_some_and(|live| !live.info().arms.is_empty())
    }

    pub fn toggle_the_terminal_box(&mut self, window: &mut Window, cx: &mut Context<SessionView>) {
        let arm = match self.target(cx) {
            Target::Arm(arm) => Some(arm),
            Target::NewArm => None,
        };
        self.terminal_box
            .update(cx, |terminal_box, cx| terminal_box.toggle(arm, window, cx));
    }

    pub fn shown_agent(&self, agent: &str) -> String {
        shown_name(&self.agents, agent).to_string()
    }

    pub fn listed_agent(&self, agent: &str) -> Option<Agent> {
        self.agents
            .iter()
            .find(|listed| listed.name == agent)
            .cloned()
    }

    pub fn another_ready_agent(&self, agent: &str) -> Option<&Agent> {
        self.agents
            .iter()
            .find(|other| other.name != agent && other.state == AgentState::Ready)
    }

    pub fn ask_an_agent(&mut self, arm: &ArmId, cx: &mut Context<SessionView>) {
        let Some(failure) = self.live(cx).and_then(|live| live.failure(arm)) else {
            return;
        };
        let ask = AskAnAgent {
            source: ErrorSource::Arm { arm: arm.clone() },
            shown: ShownError {
                message: failure.message.clone(),
                output: failure.stderr.clone(),
                at: labels::in_your_time(&failure.at, &TimeZone::system()),
            },
            folder: None,
        };
        cx.emit(ask);
    }

    pub fn set_ask_error(
        &mut self,
        error: Option<(ErrorSource, String)>,
        cx: &mut Context<SessionView>,
    ) {
        let story = self.side_pane.read(cx).story().clone();
        story.update(cx, |story, cx| story.set_ask_error(error.as_ref(), cx));
        let theirs = self.side_pane.read(cx).pull_request_story().clone();
        theirs.update(cx, |story, cx| story.set_ask_error(error.as_ref(), cx));
        self.editor
            .update(cx, |editor, cx| editor.set_ask_error(error.as_ref(), cx));
        let terminal = self.side_pane.read(cx).terminal().clone();
        terminal.update(cx, |terminal, cx| {
            terminal.set_ask_error(error.as_ref(), cx)
        });
        self.terminal_box.update(cx, |terminal_box, cx| {
            terminal_box.set_ask_error(error.as_ref(), cx)
        });
        self.keep_rule
            .update(cx, |keep, cx| keep.set_ask_error(error.as_ref(), cx));
        self.ask_error = error;
        self.sync_scroller(cx);
        cx.notify();
    }

    pub fn ask_error_of(&self, arm: &ArmId) -> Option<&String> {
        self.ask_error
            .as_ref()
            .filter(
                |(source, _)| matches!(source, ErrorSource::Arm { arm: failed } if failed == arm),
            )
            .map(|(_, error)| error)
    }

    pub fn offered_modes(&self) -> Vec<PermissionMode> {
        self.mode_options
            .iter()
            .filter(|option| option.is_offered())
            .map(|option| option.mode)
            .collect()
    }

    fn stop_all_state(&self, cx: &App) -> Option<StopAll> {
        let live = self.live(cx)?;
        Some(StopAll::of(&live.info().arms, self.stopping_all))
    }

    fn forget_a_question_with_no_turn(&mut self, cx: &App) {
        let still_asks = self
            .stop_all_state(cx)
            .is_some_and(|stop_all| stop_all.asks);
        self.asking_to_stop_all &= still_asks;
    }

    pub fn has_a_running_arm(&self, cx: &App) -> bool {
        self.live(cx)
            .is_some_and(|live| live.info().arms.iter().any(|arm| arm.state.is_live()))
    }

    pub fn set_asking_to_stop_all(&mut self, asking: bool, cx: &mut Context<SessionView>) {
        self.asking_to_stop_all = asking;
        cx.notify();
    }

    pub fn ask_or_stop_all(&mut self, cx: &mut Context<SessionView>) {
        match self.stop_all_state(cx) {
            Some(stop_all) if stop_all.is_off() => {}
            Some(stop_all) if stop_all.asks => self.set_asking_to_stop_all(true, cx),
            Some(_) => self.stop_all(cx),
            None => {}
        }
    }

    pub fn stop_all(&mut self, cx: &mut Context<SessionView>) {
        let Some(session) = self.session.clone() else {
            return;
        };
        if self.stopping_all {
            return;
        }
        let running: Vec<ArmId> = self
            .live(cx)
            .map(|live| running_arms(live.info()))
            .unwrap_or_default();
        self.stopping_all = true;
        self.stopping.extend(running.iter().cloned());
        self.header_error = None;
        let stopping = self.connection.update(cx, |connection, cx| {
            connection.stop_session(session.clone(), cx)
        });
        cx.notify();
        cx.spawn(async move |view, cx| {
            let stopped = stopping.await.map(|_| ());
            view.update(cx, |view, cx| {
                if view.session.as_ref() == Some(&session) {
                    view.stopping_all = false;
                }
                view.stopped(&session, &running, stopped, cx)
            })
            .ok();
        })
        .detach();
    }

    fn stopped(
        &mut self,
        session: &SessionId,
        arms: &[ArmId],
        stopped: Result<(), CallError>,
        cx: &mut Context<SessionView>,
    ) {
        if self.session.as_ref() != Some(session) {
            return;
        }
        if let Err(error) = stopped {
            for arm in arms {
                self.stopping.remove(arm);
            }
            self.header_error = Some(error.to_string());
        }
        cx.notify();
    }

    pub fn add_folder(&mut self, cx: &mut Context<SessionView>) {
        let Some(session) = self.session.clone() else {
            return;
        };
        if self.adding_folder {
            return;
        }
        self.adding_folder = true;
        self.header_error = None;
        let picking = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(labels::ADD_FOLDER_PROMPT.into()),
        });
        cx.notify();
        cx.spawn(async move |view, cx| {
            let picked = match picking.await {
                Ok(Ok(paths)) => Ok(paths.and_then(|paths| paths.into_iter().next())),
                Ok(Err(error)) => Err(error.to_string()),
                Err(_) => Ok(None),
            };
            view.update(cx, |view, cx| view.folder_picked(session, picked, cx))
                .ok();
        })
        .detach();
    }

    fn folder_picked(
        &mut self,
        session: SessionId,
        picked: Result<Option<PathBuf>, String>,
        cx: &mut Context<SessionView>,
    ) {
        if self.session.as_ref() != Some(&session) {
            return;
        }
        let folder = match picked {
            Ok(Some(folder)) => folder,
            Ok(None) => return self.folder_added(&session, Ok(()), cx),
            Err(error) => return self.folder_added(&session, Err(error), cx),
        };
        let adding = self.connection.update(cx, |connection, cx| {
            connection.add_folder(session.clone(), folder, cx)
        });
        cx.spawn(async move |view, cx| {
            let added = adding.await.map(|_| ()).map_err(|error| error.to_string());
            view.update(cx, |view, cx| view.folder_added(&session, added, cx))
                .ok();
        })
        .detach();
    }

    fn folder_added(
        &mut self,
        session: &SessionId,
        added: Result<(), String>,
        cx: &mut Context<SessionView>,
    ) {
        if self.session.as_ref() != Some(session) {
            return;
        }
        self.adding_folder = false;
        self.header_error = added.err();
        cx.notify();
    }

    fn drop_stopped_arms(&mut self, cx: &Context<SessionView>) {
        let Some(live) = self.live(cx) else {
            return;
        };
        let running: BTreeSet<ArmId> = running_arms(live.info()).into_iter().collect();
        self.stopping.retain(|arm| running.contains(arm));
    }

    pub fn answer(
        &mut self,
        permission: PermissionId,
        option: String,
        cx: &mut Context<SessionView>,
    ) {
        if !self.answering.insert(permission.clone()) {
            return;
        }
        self.send_answer(permission, option, cx);
    }

    fn send_answer(
        &mut self,
        permission: PermissionId,
        option: String,
        cx: &mut Context<SessionView>,
    ) {
        let answering = self.connection.update(cx, |connection, cx| {
            connection.answer_permission(permission.clone(), option, cx)
        });
        cx.notify();
        cx.spawn(async move |view, cx| {
            let answered = answering.await;
            view.update(cx, |view, cx| {
                view.answering.remove(&permission);
                if let Err(error) = answered {
                    view.composer_error = Some(error.to_string());
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    pub fn is_answering(&self, permission: &PermissionId) -> bool {
        self.answering.contains(permission)
    }

    pub fn rule_editor(&self, permission: &PermissionId) -> Option<&RuleEditor> {
        self.editors.get(permission)
    }

    pub fn open_rule_editor(
        &mut self,
        permission: PermissionId,
        window: &mut Window,
        cx: &mut Context<SessionView>,
    ) {
        if self.editors.contains_key(&permission) {
            return;
        }
        let Some(asked) = self.open_prompt(&permission, cx) else {
            return;
        };
        let editor = RuleEditor::open(&asked.suggested, window, cx);
        self.editors.insert(permission, editor);
        cx.notify();
    }

    pub fn close_rule_editor(&mut self, permission: &PermissionId, cx: &mut Context<SessionView>) {
        if self.editors.remove(permission).is_some() {
            cx.notify();
        }
    }

    pub fn pick_rule_scope(
        &mut self,
        permission: &PermissionId,
        scope: RuleScope,
        cx: &mut Context<SessionView>,
    ) {
        if let Some(editor) = self.editors.get_mut(permission) {
            editor.scope = scope;
            cx.notify();
        }
    }

    pub fn add_rules(&mut self, permission: PermissionId, cx: &mut Context<SessionView>) {
        let Some(asked) = self.open_prompt(&permission, cx) else {
            return;
        };
        let Some(allow_once) = Choices::of(&asked.options).allow_once else {
            return;
        };
        let Some(editor) = self.editors.get_mut(&permission) else {
            return;
        };
        if editor.saving {
            return;
        }
        let rules: Vec<(usize, String)> = editor
            .fields
            .iter()
            .enumerate()
            .filter(|(_, field)| !field.added)
            .map(|(index, field)| (index, field.input.read(cx).value().trim().to_string()))
            .collect();
        for field in &mut editor.fields {
            field.error = None;
        }
        if let Some((empty, _)) = rules.iter().find(|(_, rule)| rule.is_empty()) {
            editor.show_error(*empty, labels::NO_RULE.to_string());
            cx.notify();
            return;
        }
        let scope = editor.scope;
        let folder = asked.repo_folder.filter(|_| scope == RuleScope::Repo);
        editor.saving = true;
        self.answering.insert(permission.clone());
        cx.notify();
        cx.spawn(async move |view, cx| {
            for (index, rule) in rules {
                let change = PermissionRuleChangeParams {
                    scope,
                    folder: folder.clone(),
                    list: RuleList::Allow,
                    rule,
                };
                let Ok(adding) = view.update(cx, |view, cx| {
                    view.connection
                        .update(cx, |connection, cx| connection.add_rule(change, cx))
                }) else {
                    return;
                };
                let added = adding.await.map(|_| ());
                let goes_on = view.update(cx, |view, cx| {
                    view.rule_added(&permission, index, added, cx)
                });
                if !matches!(goes_on, Ok(true)) {
                    return;
                }
            }
            view.update(cx, |view, cx| {
                view.editors.remove(&permission);
                cx.notify();
                view.send_answer(permission, allow_once, cx);
            })
            .ok();
        })
        .detach();
    }

    fn rule_added(
        &mut self,
        permission: &PermissionId,
        index: usize,
        added: Result<(), CallError>,
        cx: &mut Context<SessionView>,
    ) -> bool {
        let Some(editor) = self.editors.get_mut(permission) else {
            self.answering.remove(permission);
            cx.notify();
            return false;
        };
        let error = match added {
            Ok(()) => {
                if let Some(field) = editor.fields.get_mut(index) {
                    field.added = true;
                }
                return true;
            }
            Err(error) => error,
        };
        match error {
            CallError::Rpc(error)
                if error.code == code::BAD_RULE || error.code == code::NOT_TRUSTED =>
            {
                editor.show_error(index, visible_lines(&error.message));
            }
            error => self.composer_error = Some(error.to_string()),
        }
        if let Some(editor) = self.editors.get_mut(permission) {
            editor.saving = false;
        }
        self.answering.remove(permission);
        cx.notify();
        false
    }

    fn open_prompt(
        &self,
        permission: &PermissionId,
        cx: &Context<SessionView>,
    ) -> Option<PermissionAsked> {
        let session = self.session.as_ref()?;
        self.connection
            .read(cx)
            .live_sessions()
            .prompts(session)
            .find(|prompt| &prompt.permission == permission)
            .cloned()
    }

    fn drop_closed_editors(&mut self, cx: &Context<SessionView>) {
        let Some(session) = self.session.as_ref() else {
            return;
        };
        let open: BTreeSet<PermissionId> = self
            .connection
            .read(cx)
            .live_sessions()
            .prompts(session)
            .map(|prompt| prompt.permission.clone())
            .collect();
        self.editors
            .retain(|permission, _| open.contains(permission));
        self.prompt_states
            .retain(|permission, _| open.contains(permission));
    }

    pub fn measure_prompt(&mut self, permission: &PermissionId, cx: &mut Context<SessionView>) {
        let prompt = self.prompt_states.get_mut(permission);
        if prompt.is_some_and(|prompt| prompt.subject_box.measure()) {
            draw_again(cx);
        }
    }

    #[cfg(test)]
    pub fn prompt_box(
        &self,
        permission: &str,
    ) -> &crate::permission_prompt::subject_box::SubjectBox {
        &self.prompt_states[&PermissionId(permission.to_string())].subject_box
    }

    pub fn is_open(&self, index: usize) -> bool {
        self.open_entries.contains(&index)
    }

    pub fn toggle_entry(&mut self, index: usize, cx: &mut Context<SessionView>) {
        if !self.open_entries.remove(&index) {
            self.open_entries.insert(index);
        }
        let before = self
            .shown
            .as_ref()
            .map_or(0, |shown| shown.task_rows.first.len());
        let row = before + index;
        self.scroller.update(cx, |scroller, cx| {
            scroller.remeasure_items(row..row + 1, cx);
        });
        cx.notify();
    }

    fn sync(&mut self, cx: &mut Context<SessionView>) {
        let Some(session) = self.session.clone() else {
            return;
        };
        let connection = self.connection.read(cx);
        if connection.state() != LinkState::Connected {
            return;
        }
        let loaded = (session.clone(), connection.generation());
        if self.loaded.as_ref() != Some(&loaded) {
            self.loaded = Some(loaded);
            self.history_error = None;
            self.load(session, cx);
        }
        self.load_branches(cx);
        self.forget_a_question_with_no_turn(cx);
        self.follow_the_trust_questions(cx);
        self.load_history(cx);
        self.drop_closed_editors(cx);
        self.drop_stopped_arms(cx);
        self.sync_scroller(cx);
    }

    fn follow_the_trust_questions(&mut self, cx: &Context<SessionView>) {
        let Some(live) = self.live(cx) else {
            return;
        };
        let reports = self.connection.read(cx).trust_reports();
        let waiting = reports.waiting_arms(live.info());
        let shown = self.shown_arm(cx);
        if let Some(next) = self.trust_round.follow(&waiting, shown.as_ref()) {
            self.picked = Some(Target::Arm(next));
        }
    }

    fn shown_arm(&self, cx: &App) -> Option<ArmId> {
        match self.target(cx) {
            Target::Arm(arm) => Some(arm),
            Target::NewArm => None,
        }
    }

    fn folders<'a>(&self, cx: &'a App) -> &'a [PathBuf] {
        self.session
            .as_ref()
            .and_then(|session| self.connection.read(cx).session(session))
            .map(|summary| summary.folders.as_slice())
            .unwrap_or_default()
    }

    fn asks_about_the_folder(&self, cx: &App) -> bool {
        let reports = self.connection.read(cx).trust_reports();
        reports.open_folder(self.folders(cx)).is_some()
    }

    fn trust_stage(&self, cx: &App) -> Stage {
        let shown = self.shown_arm(cx);
        let agent_of = |arm: &ArmId| {
            self.live(cx)
                .and_then(|live| live.arm_info(arm))
                .map(|info| shown_name(&self.agents, &info.agent).to_string())
                .unwrap_or_default()
        };
        let scene = Scene {
            reports: self.connection.read(cx).trust_reports(),
            folders: self.folders(cx),
            live: self.live(cx),
            shown: shown.as_ref(),
            round: &self.trust_round,
            agent_of: &agent_of,
        };
        scene.stage()
    }

    pub fn what_to_review(&self, arm: &ArmId, cx: &App) -> Option<TrustPlace> {
        let reports = self.connection.read(cx).trust_reports();
        stage::what_to_review(reports, self.live(cx)?, arm)
    }

    pub fn answer_the_notice(&mut self, answer: Answer, cx: &mut Context<SessionView>) {
        match answer {
            Answer::Review(place) => self.review_trust(place, cx),
            Answer::StartAgain(arm) => self
                .connection
                .update(cx, |connection, cx| connection.start_arm_again(arm, cx)),
        }
    }

    pub fn review_trust(&mut self, place: TrustPlace, cx: &mut Context<SessionView>) {
        if let TrustPlace::Arm(arm) = &place {
            self.picked = Some(Target::Arm(arm.clone()));
        }
        self.connection
            .update(cx, |connection, cx| connection.review_trust(&place, cx));
        cx.notify();
    }

    pub fn review_the_repo(&mut self, review: &ReviewRepoTrust, cx: &mut Context<SessionView>) {
        self.connection.update(cx, |connection, cx| {
            connection.load_trust(review.0.clone(), cx)
        });
        self.editor
            .update(cx, |editor, cx| editor.make_room_for_the_thread(cx));
    }

    #[cfg(test)]
    pub fn trust_prompt(&self) -> &Entity<TrustPrompt> {
        &self.trust_prompt
    }

    fn load(&mut self, session: SessionId, cx: &mut Context<SessionView>) {
        let (loading, listing) = self.connection.update(cx, |connection, cx| {
            (
                connection.load_session(session, cx),
                connection.list_agents(cx),
            )
        });
        cx.spawn(async move |view, cx| {
            let loaded = loading.await;
            let listed = listing.await;
            view.update(cx, |view, cx| {
                view.load_error = loaded.err().map(|error| error.to_string());
                if let Ok(listed) = listed {
                    view.set_agents(listed.agents, cx);
                }
                view.sync(cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn load_history(&mut self, cx: &mut Context<SessionView>) {
        let Target::Arm(arm) = self.target(cx) else {
            return;
        };
        let failed_before = self
            .history_error
            .as_ref()
            .is_some_and(|(failed, _)| failed == &arm);
        if failed_before || self.history(&arm, cx) != Some(History::NotLoaded) {
            return;
        }
        let loading = self.connection.update(cx, |connection, cx| {
            connection.load_history(arm.clone(), cx)
        });
        cx.spawn(async move |view, cx| {
            if let Err(error) = loading.await {
                view.update(cx, |view, cx| {
                    view.history_error = Some((arm, error.to_string()));
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
    }

    fn sync_scroller(&mut self, cx: &mut Context<SessionView>) {
        let Some(RowsNow {
            arm,
            task,
            task_rows,
            rows,
            revision,
            changed,
            tail,
        }) = self.rows_now(cx)
        else {
            self.shown = None;
            return;
        };
        let first = task_rows.first.len();
        let grows = self.shown.as_ref().filter(|shown| {
            shown.arm == arm
                && shown.task_rows.first.len() == first
                && rows >= shown.rows
                && revision >= shown.revision
        });
        match grows {
            Some(shown) => {
                let before = shown.rows;
                let last = shown.task_rows.last.len();
                let moved_tail = (shown.tail != tail).then_some(first + shown.tail.entries..before);
                let has_new_task_rows =
                    shown.task != task || shown.task_rows.last != task_rows.last;
                self.scroller.update(cx, |scroller, cx| {
                    if has_new_task_rows {
                        scroller.remeasure_items(0..first, cx);
                        scroller.remeasure_items(before - last..before, cx);
                    }
                    let changed = changed.into_iter().map(|index| first + index);
                    for index in changed.filter(|index| *index < before) {
                        scroller.remeasure_items(index..index + 1, cx);
                    }
                    if let Some(moved_tail) = moved_tail.filter(|tail| !tail.is_empty()) {
                        scroller.remeasure_items(moved_tail, cx);
                    }
                    if rows > before {
                        scroller.append(rows - before, cx);
                    }
                });
            }
            None => {
                if self.shown.as_ref().is_none_or(|shown| shown.arm != arm) {
                    self.open_entries.clear();
                }
                self.scroller
                    .update(cx, |scroller, cx| scroller.reset(rows, cx));
            }
        }
        self.shown = Some(Shown {
            arm,
            task,
            task_rows,
            rows,
            revision,
            tail,
        });
        self.scroll_to_the_turn(cx);
    }

    fn rows_now(&self, cx: &Context<SessionView>) -> Option<RowsNow> {
        let session = self.live(cx)?;
        let task = session.info().task.clone();
        let task_rows = self.task_rows(cx);
        let hides_every_arm = self.hides_every_arm(cx);
        let shown_arm = match self.target(cx) {
            Target::Arm(arm) if !hides_every_arm => Some(arm),
            Target::Arm(_) | Target::NewArm => None,
        };
        let Some(arm) = shown_arm else {
            let shows_the_task =
                task.is_some() && (hides_every_arm || session.info().arms.is_empty());
            return shows_the_task.then(|| RowsNow {
                arm: None,
                rows: task_rows.count(),
                task,
                task_rows,
                revision: 0,
                changed: Vec::new(),
                tail: Tail::default(),
            });
        };
        let live = session.arm(&arm)?;
        if live.history() != History::Loaded {
            return None;
        }
        let transcript = live.transcript();
        let tail = Tail {
            entries: transcript.entries().len(),
            waits: session.waits_for_the_limit(&arm),
            endings: session.endings(&arm),
            ask_error: self.ask_error_of(&arm).cloned(),
            arms: session
                .info()
                .arms
                .iter()
                .map(|arm| arm.arm.clone())
                .collect(),
        };
        let rows = task_rows.count()
            + tail.entries
            + usize::from(tail.waits)
            + tail.endings.len()
            + usize::from(!tail.arms.is_empty());
        let seen = self.shown.as_ref().map_or(0, |shown| shown.revision);
        Some(RowsNow {
            arm: Some(arm),
            task,
            task_rows,
            rows,
            revision: transcript.revision(),
            changed: transcript.changed_since(seen).collect(),
            tail,
        })
    }

    fn prompts_of(&self, arm: &ArmId, cx: &App) -> Vec<PermissionId> {
        let Some(session) = self.session.as_ref() else {
            return Vec::new();
        };
        self.connection
            .read(cx)
            .live_sessions()
            .prompts(session)
            .filter(|prompt| &prompt.arm == arm)
            .map(|prompt| prompt.permission.clone())
            .collect()
    }

    pub fn forget(
        &mut self,
        session: &SessionId,
        window: &mut Window,
        cx: &mut Context<SessionView>,
    ) {
        if self.session.as_ref() == Some(session) {
            self.session = None;
            self.loaded = None;
        }
        self.sync_unsent(window, cx);
        self.unsent.remove(session);
        self.editor
            .update(cx, |editor, cx| editor.forget(session, cx));
        cx.notify();
    }

    fn sync_unsent(&mut self, window: &mut Window, cx: &mut Context<SessionView>) {
        if self.composer_session == self.session {
            return;
        }
        let left = std::mem::replace(&mut self.composer_session, self.session.clone());
        let typed = self.composer.read(cx).value().to_string();
        if let Some(left) = left.filter(|_| !typed.is_empty()) {
            self.unsent.insert(left, typed);
        }
        let kept = self
            .session
            .as_ref()
            .and_then(|session| self.unsent.remove(session))
            .unwrap_or_default();
        self.composer
            .update(cx, |composer, cx| composer.set_value(kept, window, cx));
    }

    fn send(&mut self, window: &mut Window, cx: &mut Context<SessionView>) {
        self.sync_unsent(window, cx);
        let Some(target) = self.composer_target(cx) else {
            return;
        };
        let typed = self.composer.read(cx).value().trim().to_string();
        if asks_to_save_the_answer(&typed)
            && !self.sending
            && let Some(session) = self.session.clone()
        {
            return self.save_the_last_answer(session, target, typed, window, cx);
        }
        self.saved_answers.forget_what_went_wrong();
        let prompt = match self.first_message(&target, cx) {
            Some(message) => message_card::prompt(message, &typed),
            None => typed,
        };
        if prompt.is_empty() || self.sending {
            return;
        }
        let Some(session) = self.session.clone() else {
            return;
        };
        if target == Target::NewArm && asks_what_to_learn(&prompt) {
            return self.opens_the_pick(None, window, cx);
        }
        self.debt_reminder
            .update(cx, |reminder, cx| reminder.goes_away(cx));
        match target {
            Target::Arm(arm) if self.asks_for_the_next_hop(cx) => {
                self.answer_or_ask(session, arm, prompt, window, cx)
            }
            Target::Arm(arm) => self.prompt_arm(session, arm, prompt, window, cx),
            Target::NewArm => self.start_arm(session, prompt, window, cx),
        }
    }

    fn prompt_arm(
        &mut self,
        session: SessionId,
        arm: ArmId,
        prompt: String,
        window: &mut Window,
        cx: &mut Context<SessionView>,
    ) {
        let free = self
            .live(cx)
            .and_then(|live| live.arm_info(&arm))
            .is_some_and(|info| Composer::of(info).can_send());
        if !free {
            return;
        }
        let prompting = self.connection.update(cx, |connection, cx| {
            connection.prompt_arm(arm, prompt.clone(), cx)
        });
        self.sending = true;
        cx.spawn_in(window, async move |view, cx| {
            let prompted = prompting.await;
            view.update_in(cx, |view, window, cx| {
                view.sent(&session, prompt, prompted.map(|_| None), window, cx)
            })
            .ok();
        })
        .detach();
    }

    fn start_arm(
        &mut self,
        session: SessionId,
        prompt: String,
        window: &mut Window,
        cx: &mut Context<SessionView>,
    ) {
        let starting = match self.call_start_arm(&session, &prompt, None, None, &self.agents, cx) {
            Ok(starting) => starting,
            Err(error) => {
                self.composer_error = Some(error);
                cx.notify();
                return;
            }
        };
        self.sending = true;
        cx.spawn_in(window, async move |view, cx| {
            let started = starting.await;
            view.update_in(cx, |view, window, cx| {
                view.sent(
                    &session,
                    prompt,
                    started.map(|started| Some(started.arm)),
                    window,
                    cx,
                )
            })
            .ok();
        })
        .detach();
    }

    pub fn start_task(
        &mut self,
        session: SessionId,
        prompt: String,
        agent: Option<String>,
        window: &mut Window,
        cx: &mut Context<SessionView>,
    ) {
        let (loading, listing) = self.connection.update(cx, |connection, cx| {
            (
                connection.load_session(session.clone(), cx),
                connection.list_agents(cx),
            )
        });
        if asks_what_to_learn(&prompt) {
            return self.start_with_the_pick(session, agent, loading, window, cx);
        }
        cx.spawn_in(window, async move |view, cx| {
            let started = async {
                loading.await?;
                let agents = listing.await?.agents;
                let starting = view
                    .update(cx, |view, cx| {
                        view.call_start_arm(&session, &prompt, None, agent, &agents, cx)
                    })
                    .map_err(|error| NotStarted::from(error.to_string()))??;
                starting.await.map_err(NotStarted::from)
            }
            .await;
            view.update_in(cx, |view, window, cx| match started {
                Ok(started) => view.task_started(&session, started.arm, prompt, window, cx),
                Err(error) => view.keep_task(session, prompt, error, window, cx),
            })
            .ok();
        })
        .detach();
    }

    fn call_start_arm(
        &self,
        session: &SessionId,
        prompt: &str,
        learn: Option<Learn>,
        picked_agent: Option<String>,
        agents: &[Agent],
        cx: &mut Context<SessionView>,
    ) -> Result<StartingArm, String> {
        let connection = self.connection.read(cx);
        let session_model = connection
            .live_sessions()
            .session(session)
            .and_then(|live| live.info().model.as_ref());
        let agent = picked_agent
            .or_else(|| agent_for_new_arm(session_model, connection.your_model(), agents))
            .ok_or_else(|| labels::NO_AGENT_READY.to_string())?;
        let open_file = self.open_file_in(session, cx);
        let params = ArmStartParams {
            session: session.clone(),
            repo: None,
            agent,
            prompt: prompt.to_string(),
            worktree_of: None,
            model: None,
            arm_file: None,
            open_file,
            learn,
        };
        Ok(self
            .connection
            .update(cx, |connection, cx| connection.start_arm(params, cx)))
    }

    fn open_file_in(&self, session: &SessionId, cx: &App) -> Option<PathBuf> {
        let file = self.editor.read(cx).shown_file()?;
        let place = file.disk.place.as_ref()?;
        (file.key.session == *session).then(|| place.path.clone())
    }

    fn task_started(
        &mut self,
        session: &SessionId,
        arm: ArmId,
        prompt: String,
        window: &mut Window,
        cx: &mut Context<SessionView>,
    ) {
        if self.session.as_ref() == Some(session) {
            self.pick(Target::Arm(arm), cx);
            self.look_for_a_rule(session, prompt, window, cx);
        }
    }

    fn keep_task(
        &mut self,
        session: SessionId,
        prompt: String,
        error: NotStarted,
        window: &mut Window,
        cx: &mut Context<SessionView>,
    ) {
        self.sync_unsent(window, cx);
        if self.session.as_ref() != Some(&session) {
            let kept = self.unsent.remove(&session).unwrap_or_default();
            self.unsent.insert(session, add_paragraph(kept, prompt));
            return;
        }
        self.pick(Target::NewArm, cx);
        let typed = self.composer.read(cx).value().to_string();
        self.composer.update(cx, |composer, cx| {
            composer.set_value(add_paragraph(typed, prompt), window, cx)
        });
        self.show_not_started(error);
        cx.notify();
    }

    fn sent(
        &mut self,
        session: &SessionId,
        prompt: String,
        result: Result<Option<ArmId>, CallError>,
        window: &mut Window,
        cx: &mut Context<SessionView>,
    ) {
        self.sending = false;
        self.composer_keeps_the_focus = false;
        self.sync_unsent(window, cx);
        if self.session.as_ref() != Some(session) {
            if result.is_ok() {
                self.unsent.remove(session);
            }
            cx.notify();
            return;
        }
        match result {
            Ok(started) => {
                self.composer_error = None;
                self.cant_start = None;
                self.composer
                    .update(cx, |composer, cx| composer.set_value("", window, cx));
                if let Some(arm) = started {
                    self.pick(Target::Arm(arm), cx);
                }
                self.look_for_a_rule(session, prompt, window, cx);
            }
            Err(error) => self.show_not_started(NotStarted::from(error)),
        }
        cx.notify();
    }

    fn show_error(&mut self, error: &CallError, cx: &mut Context<SessionView>) {
        self.composer_error = Some(error.to_string());
        cx.notify();
    }

    fn escape(&mut self, _: &Escape, _: &mut Window, cx: &mut Context<SessionView>) {
        if self.closes_the_file_on_the_map(cx) {
            return;
        }
        let Some(Target::Arm(arm)) = self.composer_target(cx) else {
            return;
        };
        let in_turn = self
            .live(cx)
            .and_then(|live| live.arm_info(&arm))
            .is_some_and(|info| info.in_turn);
        if in_turn {
            self.cancel(arm, cx);
        } else {
            self.skips_the_trace(cx);
        }
    }

    fn first_message<'a>(&self, target: &Target, cx: &'a App) -> Option<&'a FirstMessage> {
        self.live(cx)
            .and_then(LiveSession::first_message)
            .filter(|_| *target == Target::NewArm)
    }

    fn focus_notes(&mut self, target: &Target, window: &mut Window, cx: &mut Context<SessionView>) {
        if self.focused_notes || self.first_message(target, cx).is_none() {
            return;
        }
        self.focused_notes = true;
        self.composer
            .update(cx, |composer, cx| composer.focus(window, cx));
    }

    fn follow_the_guess(
        &mut self,
        session: &SessionId,
        window: &mut Window,
        cx: &mut Context<SessionView>,
    ) {
        let is_new = self
            .guess_card
            .update(cx, |card, cx| card.follow(session, window, cx));
        if is_new && !self.is_typing(window, cx) {
            let focus = self.guess_card.read(cx).where_you_answer(cx);
            focus.focus(window, cx);
        }
        let asks = self
            .retro_card
            .update(cx, |card, cx| card.follow(session, window, cx));
        if asks && !self.is_typing(window, cx) {
            let focus = self.retro_card.read(cx).where_you_answer(cx);
            focus.into_iter().for_each(|focus| focus.focus(window, cx));
        }
        let explains = self
            .explain_card
            .update(cx, |card, cx| card.follow(session, window, cx));
        if explains && !self.is_typing(window, cx) {
            let focus = self.explain_card.read(cx).where_you_answer(cx);
            focus.into_iter().for_each(|focus| focus.focus(window, cx));
        }
        self.follow_the_lesson(window, cx);
        let hides = self
            .task(cx)
            .is_some_and(|task| task.guess_to_wait_for().is_some());
        if std::mem::replace(&mut self.hid_the_answer, hides) != hides {
            self.remeasure_every_row(cx);
        }
    }

    fn remeasure_every_row(&self, cx: &mut Context<SessionView>) {
        if let Some(shown) = &self.shown {
            let every = 0..shown.rows;
            self.scroller
                .update(cx, |scroller, cx| scroller.remeasure_items(every, cx));
        }
    }

    fn focus_a_new_compare(&self, window: &mut Window, cx: &mut Context<SessionView>) {
        let new = self
            .compare_cards
            .update(cx, |cards, cx| cards.focus_of_a_new_one(cx));
        if let Some(focus) = new.filter(|_| !self.is_typing(window, cx)) {
            focus.focus(window, cx);
        }
    }

    fn leave_the_empty_composer(
        &mut self,
        _: &LeaveTheEmptyComposer,
        window: &mut Window,
        cx: &mut Context<SessionView>,
    ) {
        if !self.composer.read(cx).value().is_empty() {
            return cx.propagate();
        }
        let first_answer = self.first_answer(cx);
        match first_answer.or_else(|| self.flash_round.read(cx).first_stop()) {
            Some(button) => button.focus(window, cx),
            None => window.focus_next(cx),
        }
    }

    pub fn go_on_typing_after_a_key(&self, window: &mut Window, cx: &mut Context<SessionView>) {
        if window.last_input_was_keyboard() {
            self.focus_the_composer(window, cx);
        }
    }

    pub fn focus_the_composer(&self, window: &mut Window, cx: &mut Context<SessionView>) {
        self.composer
            .update(cx, |composer, cx| composer.focus(window, cx));
    }

    fn first_answer(&self, cx: &App) -> Option<FocusHandle> {
        let Target::Arm(arm) = self.target(cx) else {
            return None;
        };
        let first = self.prompts_of(&arm, cx).into_iter().next()?;
        let is_answered_with_buttons =
            !self.is_answering(&first) && self.rule_editor(&first).is_none();
        let prompt = self.prompt_states.get(&first)?;
        is_answered_with_buttons.then(|| prompt.first_answer.clone())
    }

    fn is_typing(&self, window: &Window, cx: &App) -> bool {
        let contexts = window.context_stack();
        let is_in = |name: &str| contexts.iter().any(|context| context.contains(name));
        let is_in_an_empty_composer =
            is_in(composer::KEY_CONTEXT) && self.composer.read(cx).value().is_empty();
        let types_text = [
            TEXT_INPUT,
            terminal_tab::KEY_CONTEXT,
            editor::view::KEY_CONTEXT,
        ]
        .into_iter()
        .any(is_in);
        let is_kept =
            self.composer_keeps_the_focus || self.flash_round.read(cx).has_the_focus(window, cx);
        is_kept || (types_text && !is_in_an_empty_composer)
    }

    fn message_card(&self, target: &Target, cx: &Context<SessionView>) -> Option<AnyElement> {
        let session = self.session.as_ref()?;
        let message = self.first_message(target, cx)?;
        Some(message_card::render(
            session,
            message,
            &self.message_card,
            cx,
        ))
    }

    #[cfg(test)]
    pub fn message_card_state(&self) -> &MessageCardState {
        &self.message_card
    }

    pub fn toggle_log(&mut self, cx: &mut Context<SessionView>) {
        self.message_card.log.toggle();
        cx.notify();
    }

    pub fn scroll_log(&mut self, distance: Pixels, cx: &mut Context<SessionView>) {
        if self.message_card.log.scroll_by(distance) {
            cx.notify();
        }
    }

    fn fit_message_card(&mut self, room_below: Pixels, cx: &mut Context<SessionView>) {
        if self.message_card.fit(room_below) {
            draw_again(cx);
        }
    }

    pub fn live<'a>(&self, cx: &'a App) -> Option<&'a LiveSession> {
        let session = self.session.as_ref()?;
        self.connection.read(cx).live_sessions().session(session)
    }

    fn history(&self, arm: &ArmId, cx: &Context<SessionView>) -> Option<History> {
        self.live(cx)?.arm(arm).map(|live| live.history())
    }

    pub fn target(&self, cx: &App) -> Target {
        let live = self.live(cx);
        let known = |arm: &ArmId| {
            live.is_some_and(|live| live.arm_info(arm).is_some() || live.arm(arm).is_some())
        };
        match &self.picked {
            Some(Target::Arm(arm)) if known(arm) => Target::Arm(arm.clone()),
            Some(Target::NewArm) => Target::NewArm,
            _ => self.arm_that_teaches(cx).unwrap_or_else(|| {
                let first = live.and_then(|live| live.info().arms.first());
                first.map_or(Target::NewArm, |first| Target::Arm(first.arm.clone()))
            }),
        }
    }

    pub fn arms_row(&self, view: WeakEntity<SessionView>, cx: &App) -> Option<AnyElement> {
        let live = self.live(cx)?;
        let info = live.info();
        if info.arms.is_empty() {
            return None;
        }
        let target = self.target(cx);
        let asking = self.connection.read(cx).trust_reports().waiting_arms(info);
        let run = info.task.as_ref().and_then(|task| task.run.as_ref());
        let palette = cx.palette();
        let count = ActionsCount {
            count: activity::actions(live),
            room: self.room_for_the_count.clone(),
        };
        let row = div()
            .debug_selector(|| "arm-chips".to_string())
            .relative()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_1p5()
            .px(px(10.))
            .py_2()
            .rounded(px(8.))
            .border_1()
            .border_color(hsla(palette.border))
            .bg(hsla(palette.subtle))
            .children(info.arms.iter().map(|arm| {
                let state = ChipState {
                    agent: shown_name(&self.agents, &arm.agent).to_string(),
                    mode_note: labels::mode_note(arm, self.mode_outcomes.get(&arm.arm)),
                    selected: target == Target::Arm(arm.arm.clone()),
                    asking: !self.prompts_of(&arm.arm, cx).is_empty(),
                    stopping: self.stopping.contains(&arm.arm),
                    starting: self
                        .live(cx)
                        .is_some_and(|live| live.starting(&arm.arm).is_some()),
                    asks_for_trust: asking.contains(&arm.arm),
                    can_attach: labels::can_attach(arm, &self.agents),
                    in_the_terminal_tab: self.terminal_box.read(cx).has_a_terminal(&arm.arm, cx),
                    handed_over_no_decisions: run
                        .is_some_and(|run| run.handed_over_no_decisions(&arm.arm)),
                    card_open: self.card.is_open(&arm.arm),
                    model: arm
                        .model
                        .as_ref()
                        .map(|model| labels::model_label(model, &self.agents)),
                    bounds: self.card.bounds(),
                };
                arm_chip::render(arm, state, view.clone(), cx)
            }))
            .child(
                div()
                    .relative()
                    .child(self.room_for_the_count.measure_the_last_chip(view.clone()))
                    .child(arm_chip::new_arm(
                        target == Target::NewArm,
                        view.clone(),
                        cx,
                    )),
            )
            .child(self.room_for_the_count.measure_the_row(view.clone()))
            .children(count.render(view.clone(), cx))
            .child(arm_card::pointer_watch(view));
        Some(row.into_any_element())
    }

    fn loading(&self, cx: &Context<SessionView>) -> AnyElement {
        let text = self
            .load_error
            .clone()
            .unwrap_or_else(|| labels::LOADING_SESSION.to_string());
        line(text, cx)
    }

    fn history_error_of(&self, arm: &ArmId) -> Option<&String> {
        self.history_error
            .as_ref()
            .filter(|(failed, _)| failed == arm)
            .map(|(_, error)| error)
    }

    fn scrolls(&self, arm: &ArmId) -> bool {
        self.history_error_of(arm).is_none() && self.shown.is_some()
    }

    fn thread(&self, arm: &ArmId, info: &SessionInfo, cx: &Context<SessionView>) -> AnyElement {
        if let Some(error) = self.history_error_of(arm) {
            return line(labels::history_failed(error), cx);
        }
        if self.shown.is_none() {
            return line(labels::LOADING_TRANSCRIPT.to_string(), cx);
        }
        let rows = Rows {
            connection: self.connection.clone(),
            view: cx.entity().downgrade(),
            session: info.session.clone(),
            arm: arm.clone(),
        };
        self.scrolling_thread(Some(rows), cx)
    }

    fn scrolling_thread(&self, arm: Option<Rows>, cx: &Context<SessionView>) -> AnyElement {
        let task = self.task_rows(cx);
        let strip_row = task.strip_row();
        let rows = Rc::new(ThreadRows {
            view: cx.entity().downgrade(),
            arm_rows: self
                .shown
                .as_ref()
                .map_or(0, |shown| shown.rows - shown.task_rows.count()),
            task,
            arm,
        });
        div()
            .debug_selector(|| "transcript".to_string())
            .flex_1()
            .min_h_0()
            .size_full()
            .child(
                MessageScroller::new("transcript", self.scroller.clone(), move |index, _, cx| {
                    rows.render(index, cx)
                })
                .with_list_style(StyleRefinement::default().pt(px(28.)).pb(ROW_GAP).px_8())
                .with_row_style(StyleRefinement::default().pb_0())
                .size_full(),
            )
            .child(in_view::follow_the_scroll(
                self.strip_in_view.clone(),
                strip_row,
                self.scroller.clone(),
            ))
            .contain_text_selection("transcript-text")
            .into_any_element()
    }

    fn prompt_cards(&mut self, target: &Target, cx: &Context<SessionView>) -> Vec<AnyElement> {
        self.add_prompt_states(target, cx);
        let (Target::Arm(arm), Some(session)) = (target, self.session.as_ref()) else {
            return Vec::new();
        };
        let connection = self.connection.read(cx);
        let sessions = connection.live_sessions();
        let info = sessions
            .session(session)
            .and_then(|live| live.arm_info(arm));
        let view = cx.entity().downgrade();
        sessions
            .prompts(session)
            .filter(|asked| &asked.arm == arm)
            .filter_map(|asked| {
                let prompt = Prompt {
                    asked,
                    own: info
                        .map(|info| RepoOrFolder::of(Some(&info.repo)))
                        .unwrap_or_default(),
                    agent: info.map_or("", |info| shown_name(&self.agents, &info.agent)),
                    worktree: info
                        .and_then(|info| info.work_folder())
                        .unwrap_or(Path::new("")),
                    mode: info
                        .and_then(|info| info.mode.as_ref())
                        .and_then(|mode| mode.mode),
                    answering: self.is_answering(&asked.permission),
                    editor: self.rule_editor(&asked.permission),
                    state: self.prompt_states.get(&asked.permission)?,
                };
                Some(permission_prompt::render(prompt, view.clone(), cx))
            })
            .collect()
    }

    fn add_prompt_states(&mut self, target: &Target, cx: &Context<SessionView>) {
        let Target::Arm(arm) = target else {
            return;
        };
        for permission in self.prompts_of(arm, cx) {
            self.prompt_states
                .entry(permission)
                .or_insert_with(|| PromptState::new(cx));
        }
    }

    fn thread_layout(
        &mut self,
        content: AnyElement,
        arms_in_thread: bool,
        target: &Target,
        window: &mut Window,
        cx: &mut Context<SessionView>,
    ) -> AnyElement {
        let arms_row = (!arms_in_thread)
            .then(|| self.arms_row(cx.entity().downgrade(), cx))
            .flatten();
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .child(content)
                    .children(arms_row.map(|row| div().px_8().pt(px(18.)).child(row))),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .min_h_0()
                    .px_8()
                    .pb_6()
                    .child(self.pick_or_composer(target, window, cx)),
            )
            .into_any_element()
    }

    fn trust_question(&self, asks_about_an_arm: bool, cx: &Context<SessionView>) -> AnyElement {
        let arms_row = asks_about_an_arm
            .then(|| self.arms_row(cx.entity().downgrade(), cx))
            .flatten();
        div()
            .id("trust-question")
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .items_center()
            .overflow_y_scroll()
            .px_8()
            .pb_12()
            .map(|area| {
                if asks_about_an_arm {
                    area.pt_5()
                } else {
                    area.pt_6()
                }
            })
            .children(arms_row.map(|row| {
                div()
                    .flex_none()
                    .w_full()
                    .max_w(px(THREAD_WIDTH))
                    .pb_5()
                    .child(row)
            }))
            .child(self.trust_prompt.clone())
            .into_any_element()
    }

    fn thread_or_composer(
        &mut self,
        info: Option<&SessionInfo>,
        target: &Target,
        window: &mut Window,
        cx: &mut Context<SessionView>,
    ) -> AnyElement {
        match (info, target) {
            (Some(_), _) if self.hides_every_arm(cx) => {
                let thread = self.scrolling_thread(None, cx);
                self.thread_layout(thread, false, target, window, cx)
            }
            (Some(info), Target::NewArm) if info.arms.is_empty() && info.task.is_some() => {
                let thread = self.scrolling_thread(None, cx);
                self.thread_layout(thread, false, target, window, cx)
            }
            (Some(info), Target::NewArm) => self.new_arm_layout(info, target, window, cx),
            (Some(info), Target::Arm(arm)) => {
                let thread = self.thread(arm, info, cx);
                let arms_in_thread = self.scrolls(arm);
                self.thread_layout(thread, arms_in_thread, target, window, cx)
            }
            (None, _) => {
                let loading = self.loading(cx);
                self.thread_layout(loading, false, target, window, cx)
            }
        }
    }

    fn with_the_side_pane(
        &self,
        thread: AnyElement,
        window: &Window,
        cx: &mut Context<SessionView>,
    ) -> AnyElement {
        let place = if is_narrow(window) {
            Place::InOneColumn
        } else {
            Place::NextToTheThread
        };
        let editor_is_open = self.editor.read(cx).is_open();
        self.side_pane.update(cx, |pane, cx| {
            pane.cover(editor_is_open, cx);
            pane.put(place, cx);
        });
        if editor_is_open {
            return self.with_the_editor(thread, place, cx);
        }
        match place {
            Place::NextToTheThread => {
                next_to(self.under_the_strip(thread), self.side_pane.clone(), cx)
            }
            Place::InOneColumn => self.under_the_tabs(thread, cx),
        }
    }

    fn with_the_editor(
        &self,
        thread: AnyElement,
        place: Place,
        cx: &mut Context<SessionView>,
    ) -> AnyElement {
        let is_the_only_column = place == Place::InOneColumn;
        self.editor.update(cx, |editor, _| {
            editor.give_the_whole_area(is_the_only_column)
        });
        if is_the_only_column {
            return self.under_the_editor_tabs(thread, cx);
        }
        if self.editor.read(cx).is_expanded() {
            return self
                .over_the_clear_card(self.editor.clone(), cx)
                .into_any_element();
        }
        next_to(self.under_the_strip(thread), self.editor.clone(), cx)
    }

    fn under_the_strip(&self, thread: AnyElement) -> AnyElement {
        div()
            .relative()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .child(thread)
            .child(self.strip_in_view.clone())
            .into_any_element()
    }

    fn scrolls_a_thread(&self, info: Option<&SessionInfo>, target: &Target, cx: &App) -> bool {
        if self.hides_every_arm(cx) {
            return true;
        }
        match target {
            Target::Arm(arm) => self.scrolls(arm),
            Target::NewArm => info.is_some_and(|info| info.arms.is_empty() && info.task.is_some()),
        }
    }

    fn under_the_editor_tabs(&self, thread: AnyElement, cx: &Context<SessionView>) -> AnyElement {
        let shows_the_thread = self.editor.read(cx).is_behind_the_thread();
        let body = if shows_the_thread {
            div()
                .flex()
                .flex_1()
                .min_h_0()
                .child(self.under_the_strip(in_the_middle(thread).into_any_element()))
        } else {
            self.over_the_clear_card(self.editor.clone(), cx)
        };
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .child(self.editor_tabs(shows_the_thread, cx))
            .child(body)
            .into_any_element()
    }

    fn editor_tabs(&self, shows_the_thread: bool, cx: &Context<SessionView>) -> Div {
        let shown_file = self.editor.read(cx).shown_file();
        let is_unsaved = shown_file.is_some_and(OpenFile::is_unsaved);
        let thread = tab("thread-tab", labels::THREAD, None, shows_the_thread, cx)
            .on_click(cx.listener(|view, _, window, cx| view.show_the_thread(window, cx)));
        let editor = tab("editor-tab", labels::EDITOR, None, !shows_the_thread, cx)
            .children(is_unsaved.then(|| unsaved_dot("editor-tab-unsaved", cx)))
            .on_click(cx.listener(|view, _, window, cx| {
                view.editor
                    .update(cx, |editor, cx| editor.come_to_the_front(window, cx))
            }));
        tab_bar(cx).child(thread).child(editor)
    }

    fn show_the_thread(&mut self, window: &mut Window, cx: &mut Context<SessionView>) {
        self.editor
            .update(cx, |editor, cx| editor.go_behind_the_thread(cx));
        self.side_pane.update(cx, |pane, cx| pane.open_thread(cx));
        self.composer
            .update(cx, |composer, cx| composer.focus(window, cx));
    }

    fn under_the_tabs(&self, thread: AnyElement, cx: &Context<SessionView>) -> AnyElement {
        let column = div().flex().flex_col().flex_1().min_h_0();
        if !self.side_pane.read(cx).shows_the_thread() {
            return column
                .child(self.over_the_clear_card(self.side_pane.clone(), cx))
                .into_any_element();
        }
        column
            .child(div().flex_none().child(self.side_pane.clone()))
            .child(self.under_the_strip(in_the_middle(thread).into_any_element()))
            .into_any_element()
    }

    fn menu_anchor(&self, target: &Target, cx: &App) -> Anchor {
        if *target == Target::NewArm && self.task(cx).is_none() {
            Anchor::TopLeft
        } else {
            Anchor::BottomLeft
        }
    }

    fn has_no_arms(&self, cx: &App) -> bool {
        self.live(cx)
            .is_some_and(|live| live.info().arms.is_empty())
    }

    fn composer_state(
        &self,
        target: &Target,
        cx: &Context<SessionView>,
    ) -> (String, String, Composer) {
        match self.listener(cx) {
            Some(Listener::Nobody(why)) => return (why, String::new(), Composer::WaitsForGo),
            Some(Listener::Writer(arm)) => {
                let (placeholder, note, state) = self.composer_state_of(&Target::Arm(arm), cx);
                let placeholder = if state == Composer::InItsCli {
                    placeholder
                } else {
                    labels::task::CHANGE_THE_PLAN.to_string()
                };
                return (placeholder, note, state);
            }
            None => {}
        }
        self.composer_state_of(target, cx)
    }

    fn composer_state_of(
        &self,
        target: &Target,
        cx: &Context<SessionView>,
    ) -> (String, String, Composer) {
        match target {
            Target::Arm(arm) => {
                let state = self
                    .live(cx)
                    .and_then(|live| live.arm_info(arm))
                    .map_or(Composer::Free, Composer::of);
                let placeholder = if state == Composer::InItsCli {
                    labels::EXIT_THE_CLI.to_string()
                } else if self.asks_for_the_next_hop(cx) {
                    labels::trace::TYPE_IT_OR_ASK.to_string()
                } else if self.summary.read(cx).can_push(cx) {
                    labels::push::ASK_ABOUT_THE_DIFF.to_string()
                } else {
                    labels::composer_placeholder(arm)
                };
                (placeholder, state.note().to_string(), state)
            }
            Target::NewArm => {
                let session_model = self.live(cx).and_then(|live| live.info().model.as_ref());
                let your_model = self.connection.read(cx).your_model();
                let note = agent_for_new_arm(session_model, your_model, &self.agents)
                    .map(|agent| labels::new_arm_note(shown_name(&self.agents, &agent)))
                    .unwrap_or_default();
                let info = self.live(cx).map(|live| live.info());
                let is_about_a_pull_request = info.is_some_and(|info| info.pull_request.is_some());
                let (placeholder, note) = match self.first_message(target, cx) {
                    Some(_) => (labels::NOTES_PLACEHOLDER, String::new()),
                    None if is_about_a_pull_request => (ASK_ABOUT_IT, note),
                    None => (labels::NEW_ARM_PLACEHOLDER, note),
                };
                (placeholder.to_string(), note, Composer::Free)
            }
        }
    }
}

impl Render for SessionView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<SessionView>) -> impl IntoElement {
        let Some(session) = self.session.clone() else {
            return div().into_any_element();
        };
        let info = self.live(cx).map(|live| live.info().clone());
        let target = self.target(cx);
        self.sync_mode_picker(info.as_ref(), window, cx);
        self.sync_unsent(window, cx);
        self.focus_notes(&target, window, cx);
        let (question, notice, asks_about_an_arm) = match self.trust_stage(cx) {
            Stage::AsksAboutTheFolder(question) => (Some(question), None, false),
            Stage::AsksAboutTheArm(question) => (Some(question), None, true),
            Stage::ShowsTheThread(notice) => (None, notice, false),
        };
        let asks = question.is_some();
        self.follow_the_flash_round(&session, asks, window, cx);
        self.follow_the_debt(&session, asks, cx);
        self.focus_a_new_compare(window, cx);
        self.follow_the_guess(&session, window, cx);
        if asks || !self.scrolls_a_thread(info.as_ref(), &target, cx) {
            self.strip_in_view
                .update(cx, |strip, cx| strip.scrolled(false, cx));
        }
        self.trust_prompt
            .update(cx, |prompt, cx| prompt.ask(question, cx));
        let thread = if asks {
            self.trust_question(asks_about_an_arm, cx)
        } else {
            self.thread_or_composer(info.as_ref(), &target, window, cx)
        };
        let main = if self.shows_the_side_pane(cx) {
            self.with_the_side_pane(thread, window, cx)
        } else {
            self.under_the_strip(thread)
        };
        div()
            .id("session-view")
            .debug_selector(|| "session-view".to_string())
            .key_context(KEY_CONTEXT)
            .on_action(cx.listener(SessionView::start_the_plan))
            .on_action(cx.listener(SessionView::leave_the_empty_composer))
            .on_action(cx.listener(SessionView::skip_the_trace))
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .size_full()
            .bg(hsla(cx.palette().background))
            .child(self.header(&session, info.as_ref(), window, cx))
            .children(
                self.header_error
                    .clone()
                    .map(|error| session_header::header_error(error, cx)),
            )
            .children(notice.map(|notice| banner::render(notice, cx)))
            .child(main)
            .child(self.selection_menu.clone())
            .into_any_element()
    }
}

fn draw_again(cx: &mut Context<SessionView>) {
    let view = cx.entity().downgrade();
    cx.defer(move |cx| {
        view.update(cx, |_, cx| cx.notify()).ok();
    });
}

fn in_the_middle(thread: AnyElement) -> Div {
    div().flex().flex_1().min_h_0().justify_center().child(
        div()
            .flex()
            .flex_col()
            .w_full()
            .max_w(px(THREAD_WIDTH))
            .child(thread),
    )
}

fn next_to(thread: AnyElement, pane: impl IntoElement, cx: &App) -> AnyElement {
    let column = |width: f32| {
        div()
            .flex()
            .flex_col()
            .flex_grow(1.)
            .flex_shrink(1.)
            .flex_basis(px(width))
            .min_w_0()
    };
    div()
        .flex()
        .flex_1()
        .min_h_0()
        .child(column(THREAD_WIDTH).child(thread))
        .child(
            column(SIDE_PANE_WIDTH)
                .border_l_1()
                .border_color(hsla(cx.palette().border))
                .child(pane),
        )
        .into_any_element()
}

pub fn is_narrow(window: &Window) -> bool {
    window.viewport_size().width < px(NARROW_WINDOW)
}

pub fn add_paragraph(text: String, added: String) -> String {
    if text.trim().is_empty() {
        added
    } else {
        format!("{text}\n\n{added}")
    }
}

pub fn agent_for_new_arm(
    session_model: Option<&ModelSetting>,
    your_model: Option<&ModelSetting>,
    agents: &[Agent],
) -> Option<String> {
    session_model
        .and_then(|model| model.agent.clone())
        .or_else(|| your_model.and_then(|model| model.agent.clone()))
        .or_else(|| {
            let can_start = || agents.iter().filter(|agent| agent.state.can_start_an_arm());
            can_start()
                .find(|agent| agent.source != AgentSource::Installed)
                .or_else(|| can_start().next())
                .map(|agent| agent.name.clone())
        })
}

fn running_arms(info: &SessionInfo) -> Vec<ArmId> {
    info.arms
        .iter()
        .filter(|arm| arm.state == ArmState::Running)
        .map(|arm| arm.arm.clone())
        .collect()
}

fn line(text: String, cx: &Context<SessionView>) -> AnyElement {
    div()
        .debug_selector(|| "transcript-line".to_string())
        .px_8()
        .pt(px(28.))
        .text_role(TextRole::Message, cx)
        .text_color(hsla(cx.palette().muted))
        .child(text)
        .into_any_element()
}

#[cfg(test)]
mod tests {

    use super::*;

    fn agent(name: &str, state: AgentState) -> Agent {
        Agent {
            name: name.to_string(),
            shown_name: name.to_string(),
            source: AgentSource::Shipped,
            state,
            reason: None,
            version: None,
            modes: Vec::new(),
            models: Vec::new(),
            model_names: BTreeMap::new(),
            grayed_out_models: Vec::new(),
            efforts: Vec::new(),
            attach: None,
            hides_tools: Vec::new(),
            has_sandbox: false,
            details: None,
            copy: None,
            update: None,
            is_signed_out: false,
            can_sign_in: false,
            copy_bytes: None,
        }
    }

    fn model(agent: &str) -> ModelSetting {
        ModelSetting {
            agent: Some(agent.to_string()),
            name: None,
            effort: None,
        }
    }

    #[test]
    fn a_new_arm_uses_the_session_model_then_yours_then_the_first_ready_agent() {
        let agents = [
            agent("codex", AgentState::NotInstalled),
            agent("claude-code", AgentState::Ready),
        ];
        let session = model("gemini");
        let yours = model("codex");
        assert_eq!(
            agent_for_new_arm(Some(&session), Some(&yours), &agents),
            Some("gemini".to_string())
        );
        assert_eq!(
            agent_for_new_arm(None, Some(&yours), &agents),
            Some("codex".to_string())
        );
        assert_eq!(
            agent_for_new_arm(None, None, &agents),
            Some("claude-code".to_string())
        );
        assert_eq!(agent_for_new_arm(None, None, &agents[..1]), None);
    }

    #[test]
    fn an_agent_tako_still_has_to_get_keeps_its_place_in_the_list() {
        let agents = |state| {
            [
                agent("aider", AgentState::NotInstalled),
                agent("claude-code", state),
                agent("opencode", AgentState::Ready),
            ]
        };
        let first = |state| agent_for_new_arm(None, None, &agents(state));
        for state in [
            AgentState::NeedsFetch,
            AgentState::Fetching,
            AgentState::Ready,
        ] {
            assert_eq!(first(state), Some("claude-code".to_string()));
        }
        assert_eq!(
            first(AgentState::NotInstalled),
            Some("opencode".to_string())
        );
    }
}
