pub mod labels;
pub mod standing;
mod view;

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    App, Bounds, ClipboardItem, Context, Entity, EventEmitter, FocusHandle, Pixels, Subscription,
    Task, Window,
};
use jiff::Timestamp;
use jiff::tz::TimeZone;
use serde::de::DeserializeOwned;
use tako_app::terminal::{ListedTerminal, TerminalKey};
use tako_protocol::arm::ArmId;
use tako_protocol::ask::{ErrorSource, ShownError};
use tako_protocol::rule::NotTrustedData;
use tako_protocol::session::{SessionArm, SessionInfo};
use tako_protocol::terminal::{CantStartShellData, MAX_TERMINALS, TooManyTerminalsData};
use tako_protocol::trust::{RepoTrust, TrustPlace};
use tako_protocol::types::SessionId;
use tako_protocol::{CallError, code};

use self::standing::{Known, Standing, Untrusted, WhyNot, terminal_of};
pub use self::view::{BETWEEN_THE_LABEL_AND_THE_KEYS, SHORTCUT, header_button};
use crate::connection::Connection;
use crate::session_view::AskAnAgent;
use crate::terminal_tab::TerminalTab;

const COPIED_SHOWS_FOR: Duration = Duration::from_secs(2);

pub struct ShowTerminal(pub TerminalKey);
pub struct ReviewTrust(pub TrustPlace);

struct OpenBox {
    picked: Option<ArmId>,
    focus: FocusHandle,
    focus_before: Option<FocusHandle>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Refusal {
    ProtectionIsOff,
    TooManyTerminals(usize),
    Failed { message: String, at: Timestamp },
}

struct Copied {
    arm: ArmId,
    _until: Task<()>,
}

pub struct TerminalBox {
    connection: Entity<Connection>,
    terminal: Entity<TerminalTab>,
    session: Option<SessionId>,
    open: Option<OpenBox>,
    opening: Option<ArmId>,
    refused: Option<(ArmId, Refusal)>,
    untrusted: Untrusted,
    ask_error: Option<String>,
    copied: Option<Copied>,
    button_place: Rc<Cell<Bounds<Pixels>>>,
    _subscription: Subscription,
}

impl EventEmitter<ShowTerminal> for TerminalBox {}
impl EventEmitter<ReviewTrust> for TerminalBox {}
impl EventEmitter<AskAnAgent> for TerminalBox {}

impl TerminalBox {
    pub fn new(
        connection: Entity<Connection>,
        terminal: Entity<TerminalTab>,
        cx: &mut Context<TerminalBox>,
    ) -> TerminalBox {
        let subscription = cx.observe(&connection, |_, _, cx| cx.notify());
        TerminalBox {
            connection,
            terminal,
            session: None,
            open: None,
            opening: None,
            refused: None,
            untrusted: Untrusted::default(),
            ask_error: None,
            copied: None,
            button_place: Rc::default(),
            _subscription: subscription,
        }
    }

    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }

    pub fn show_session(&mut self, session: Option<SessionId>, cx: &mut Context<TerminalBox>) {
        if self.session == session {
            return;
        }
        self.session = session;
        self.open = None;
        self.copied = None;
        self.refused = None;
        self.ask_error = None;
        self.untrusted = Untrusted::default();
        cx.notify();
    }

    pub fn toggle(
        &mut self,
        arm: Option<ArmId>,
        window: &mut Window,
        cx: &mut Context<TerminalBox>,
    ) {
        if self.is_open() {
            self.close(window, cx);
        } else {
            self.open(arm, window, cx);
        }
    }

    pub fn open(&mut self, arm: Option<ArmId>, window: &mut Window, cx: &mut Context<TerminalBox>) {
        if self.arms(cx).is_empty() {
            return;
        }
        let focus = cx.focus_handle();
        let focus_before = window.focused(cx);
        focus.focus(window, cx);
        self.open = Some(OpenBox {
            picked: arm,
            focus,
            focus_before,
        });
        self.look_again(cx);
        cx.notify();
    }

    pub fn close(&mut self, window: &mut Window, cx: &mut Context<TerminalBox>) {
        let Some(open) = self.open.take() else {
            return;
        };
        if let Some(before) = open.focus_before {
            before.focus(window, cx);
        }
        self.copied = None;
        self.refused = None;
        self.ask_error = None;
        cx.notify();
    }

    fn look_again(&mut self, cx: &mut Context<TerminalBox>) {
        self.connection
            .update(cx, |connection, cx| connection.list_agents(cx))
            .detach();
        for place in self.places_to_check(cx) {
            let checking = self
                .connection
                .update(cx, |connection, cx| connection.repo_trust(place, cx));
            let session = self.session.clone();
            cx.spawn(async move |this, cx| {
                let checked = checking.await;
                this.update(cx, |this, cx| {
                    if let Ok(report) = checked
                        && this.session == session
                    {
                        this.note_trust(report, cx);
                    }
                })
                .ok();
            })
            .detach();
        }
    }

    fn places_to_check(&self, cx: &App) -> Vec<TrustPlace> {
        let Some(info) = self.info(cx) else {
            return Vec::new();
        };
        let folders = info.folders.iter().cloned().map(TrustPlace::Folder);
        let arms = info.arms.iter().map(|arm| TrustPlace::from(&arm.arm));
        folders.chain(arms).collect()
    }

    fn note_trust(&mut self, report: RepoTrust, cx: &mut Context<TerminalBox>) {
        self.untrusted.note(report);
        cx.notify();
    }

    fn info<'a>(&self, cx: &'a App) -> Option<&'a SessionInfo> {
        let connection = self.connection.read(cx);
        let live = connection.live_sessions().session(self.session.as_ref()?)?;
        Some(live.info())
    }

    fn arms<'a>(&self, cx: &'a App) -> &'a [SessionArm] {
        self.info(cx).map_or(&[], |info| &info.arms)
    }

    fn terminals<'a>(&self, cx: &'a App) -> &'a [ListedTerminal] {
        let lists = self.connection.read(cx).terminals();
        self.session
            .as_ref()
            .map_or(&[], |session| lists.of(session))
    }

    fn picked<'a>(&self, cx: &'a App) -> Option<&'a SessionArm> {
        let arms = self.arms(cx);
        let picked = self.open.as_ref()?.picked.as_ref();
        arms.iter()
            .find(|arm| Some(&arm.arm) == picked)
            .or(arms.first())
    }

    fn standing(&self, arm: &SessionArm, cx: &App) -> Standing {
        let known = Known {
            agents: self.connection.read(cx).agents(),
            terminals: self.terminals(cx),
            untrusted: &self.untrusted,
        };
        known.standing(arm)
    }

    fn refusal(&self, arm: &ArmId, cx: &App) -> Option<Refusal> {
        let connection = self.connection.read(cx);
        if connection.refuses_every_terminal() {
            return Some(Refusal::ProtectionIsOff);
        }
        if connection.status().terminals.len() >= MAX_TERMINALS {
            return Some(Refusal::TooManyTerminals(MAX_TERMINALS));
        }
        let (refused, refusal) = self.refused.as_ref()?;
        (refused == arm).then(|| refusal.clone())
    }

    fn pick(&mut self, arm: ArmId, cx: &mut Context<TerminalBox>) {
        if let Some(open) = &mut self.open {
            open.picked = Some(arm);
            cx.notify();
        }
    }

    fn pick_the_next(&mut self, step: isize, cx: &mut Context<TerminalBox>) {
        let arms = self.arms(cx);
        let Some(picked) = self.picked(cx) else {
            return;
        };
        let place = arms.iter().position(|arm| arm.arm == picked.arm);
        let next = place.unwrap_or(0) as isize + step;
        let next = next.rem_euclid(arms.len() as isize) as usize;
        self.pick(arms[next].arm.clone(), cx);
    }

    fn press_the_first_button(&mut self, window: &mut Window, cx: &mut Context<TerminalBox>) {
        let Some(arm) = self.picked(cx) else {
            return;
        };
        match self.standing(arm, cx) {
            Standing::CanOpen => self.open_the_picked_arm(window, cx),
            Standing::InTheTerminalTab(key) => self.show_the_terminal(key, window, cx),
            Standing::CantOpen(WhyNot::NotTrusted(report)) => self.review(report, window, cx),
            Standing::CantOpen(_) => {}
        }
    }

    fn can_open_a_terminal(&self, arm: &ArmId, cx: &App) -> bool {
        let is_refused = matches!(
            self.refusal(arm, cx),
            Some(Refusal::ProtectionIsOff | Refusal::TooManyTerminals(_))
        );
        self.opening.is_none() && !is_refused
    }

    fn open_the_picked_arm(&mut self, window: &mut Window, cx: &mut Context<TerminalBox>) {
        let Some(arm) = self.picked(cx).map(|arm| arm.arm.clone()) else {
            return;
        };
        if !self.can_open_a_terminal(&arm, cx) {
            return;
        }
        self.refused = None;
        self.ask_error = None;
        self.opening = Some(arm.clone());
        let session = self.session.clone();
        let opening = self
            .terminal
            .update(cx, |tab, cx| tab.open_arm(arm.clone(), cx));
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let opened = opening.await;
            this.update_in(cx, |this, window, cx| {
                this.opening = None;
                if this.session == session {
                    this.opened(arm, opened, window, cx);
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn opened(
        &mut self,
        arm: ArmId,
        opened: Result<TerminalKey, CallError>,
        window: &mut Window,
        cx: &mut Context<TerminalBox>,
    ) {
        match opened {
            Ok(key) if self.is_open() => self.show_the_terminal(key, window, cx),
            Ok(_) => {}
            Err(error) => self.refused_to_open(arm, &error, cx),
        }
    }

    fn refused_to_open(&mut self, arm: ArmId, error: &CallError, cx: &mut Context<TerminalBox>) {
        if let Some(data) = data_of::<NotTrustedData>(error, code::NOT_TRUSTED) {
            return self.ask_what_isnt_trusted(arm, data, cx);
        }
        let too_many = data_of::<TooManyTerminalsData>(error, code::TOO_MANY_TERMINALS);
        let refusal = too_many.map_or_else(
            || Refusal::Failed {
                message: why_it_failed(error, &arm),
                at: Timestamp::now(),
            },
            |data| Refusal::TooManyTerminals(data.limit),
        );
        self.refused = Some((arm, refusal));
        cx.notify();
    }

    fn ask_what_isnt_trusted(
        &mut self,
        arm: ArmId,
        data: NotTrustedData,
        cx: &mut Context<TerminalBox>,
    ) {
        let place = data
            .arm
            .map_or(TrustPlace::Folder(data.folder), TrustPlace::Arm);
        let checking = self
            .connection
            .update(cx, |connection, cx| connection.repo_trust(place, cx));
        cx.spawn(async move |this, cx| {
            let checked = checking.await;
            this.update(cx, |this, cx| {
                let shown = this.arms(cx).iter().find(|one| one.arm == arm);
                match (checked, shown.cloned()) {
                    (Ok(report), Some(shown)) if report.state.needs_an_answer() => {
                        this.untrusted.note_refusal(&shown, report);
                        cx.notify();
                    }
                    (Err(error), Some(_)) => {
                        let message = error.to_string();
                        let at = Timestamp::now();
                        this.refused = Some((arm, Refusal::Failed { message, at }));
                        cx.notify();
                    }
                    _ => {}
                }
            })
            .ok();
        })
        .detach();
    }

    pub fn has_a_terminal(&self, arm: &ArmId, cx: &App) -> bool {
        terminal_of(arm, self.terminals(cx)).is_some()
    }

    pub fn show_the_terminal_of(
        &mut self,
        arm: &ArmId,
        window: &mut Window,
        cx: &mut Context<TerminalBox>,
    ) {
        let listed = terminal_of(arm, self.terminals(cx));
        if let Some(key) = listed.map(|listed| listed.key.clone()) {
            self.show_the_terminal(key, window, cx);
        }
    }

    pub fn show(&self, key: TerminalKey, cx: &mut Context<TerminalBox>) {
        cx.emit(ShowTerminal(key));
    }

    fn show_the_terminal(
        &mut self,
        key: TerminalKey,
        window: &mut Window,
        cx: &mut Context<TerminalBox>,
    ) {
        self.close(window, cx);
        cx.emit(ShowTerminal(key));
    }

    fn review(&mut self, report: RepoTrust, window: &mut Window, cx: &mut Context<TerminalBox>) {
        self.close(window, cx);
        let place = report.place();
        self.connection.update(cx, |connection, cx| {
            connection.ask_before_the_cli_opens(report, cx)
        });
        cx.emit(ReviewTrust(place));
    }

    fn copy(&mut self, cx: &mut Context<TerminalBox>) {
        let (Some(session), Some(arm)) = (&self.session, self.picked(cx)) else {
            return;
        };
        let arm = arm.arm.clone();
        let command = labels::attach_command(session, &arm);
        cx.write_to_clipboard(ClipboardItem::new_string(command));
        let until = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(COPIED_SHOWS_FOR).await;
            this.update(cx, |this, cx| {
                this.copied = None;
                cx.notify();
            })
            .ok();
        });
        self.copied = Some(Copied { arm, _until: until });
        cx.notify();
    }

    fn has_copied(&self, arm: &ArmId) -> bool {
        self.copied
            .as_ref()
            .is_some_and(|copied| &copied.arm == arm)
    }

    fn ask_an_agent(&mut self, message: String, at: Timestamp, cx: &mut Context<TerminalBox>) {
        let worktree = self.picked(cx).and_then(|arm| arm.worktree.clone());
        let (Some(session), Some(folder)) = (self.session.clone(), worktree) else {
            return;
        };
        cx.emit(AskAnAgent {
            folder: None,
            source: ErrorSource::Terminal { session, folder },
            shown: ShownError {
                message,
                output: String::new(),
                at: crate::labels::in_your_time(&at.to_string(), &TimeZone::system()),
            },
        });
    }

    pub fn set_ask_error(
        &mut self,
        error: Option<&(ErrorSource, String)>,
        cx: &mut Context<TerminalBox>,
    ) {
        self.ask_error = error
            .filter(|(source, _)| matches!(source, ErrorSource::Terminal { .. }))
            .map(|(_, error)| error.clone());
        cx.notify();
    }
}

fn data_of<T: DeserializeOwned>(error: &CallError, code: i32) -> Option<T> {
    let CallError::Rpc(error) = error else {
        return None;
    };
    (error.code == code).then(|| error.data_as()).flatten()
}

fn why_it_failed(error: &CallError, arm: &ArmId) -> String {
    data_of::<CantStartShellData>(error, code::CANT_START_SHELL).map_or_else(
        || error.to_string(),
        |data| labels::cant_open_a_terminal(&data.reason, arm),
    )
}
