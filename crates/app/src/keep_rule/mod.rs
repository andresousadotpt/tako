pub mod selection_menu;
mod view;

use std::path::Path;

use gpui::{AppContext, Context, Entity, EventEmitter, Subscription, Task, Window};
use gpui_component::input::{InputEvent, InputState};
use jiff::Timestamp;
use jiff::tz::TimeZone;
use tako_protocol::arm::ArmId;
use tako_protocol::ask::{ErrorSource, ShownError};
use tako_protocol::business_knowledge::{KeepRuleParams, KeepRuleResult, RuleInAPromptParams};
use tako_protocol::session::SessionInfo;
use tako_protocol::storage::RepoId;
use tako_protocol::types::SessionId;
use tako_protocol::{CallError, code};

use crate::connection::Connection;
use crate::labels::in_your_time;
use crate::labels::keep_rule as labels;
use crate::session_view::AskAnAgent;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Line {
    TaskPrompt,
    Entry(ArmId, usize),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Under {
    Prompt(String),
    Line(Line),
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Trouble {
    HasASecret,
    CantSave(String),
}

enum Stage {
    Asks(Option<Trouble>),
    Saving,
    Kept {
        kept: KeepRuleResult,
        not_undone: Option<String>,
    },
}

struct Card {
    session: SessionId,
    under: Under,
    field: Entity<InputState>,
    repo: RepoId,
    stage: Stage,
    shows_the_repos: bool,
    ask_error: Option<String>,
    _events: Subscription,
}

pub struct KeepRule {
    connection: Entity<Connection>,
    card: Option<Card>,
    work: Option<Task<()>>,
}

impl EventEmitter<AskAnAgent> for KeepRule {}

pub fn repos_that_keep_rules(info: &SessionInfo) -> Vec<RepoId> {
    let repos = info.repos.iter();
    let in_yours = repos.filter(|entry| !info.is_scratch(&entry.folder));
    in_yours.map(|entry| entry.repo.clone()).collect()
}

impl KeepRule {
    pub fn new(connection: Entity<Connection>) -> KeepRule {
        KeepRule {
            connection,
            card: None,
            work: None,
        }
    }

    pub fn under(&self, session: &SessionId) -> Option<&Under> {
        let own = self.card.as_ref().filter(|card| card.session == *session)?;
        Some(&own.under)
    }

    pub fn asks_in(&self, session: &SessionId) -> bool {
        let asks = |card: &Card| card.session == *session && matches!(card.stage, Stage::Asks(_));
        self.card.as_ref().is_some_and(asks)
    }

    pub fn look_in(
        &mut self,
        session: SessionId,
        prompt: String,
        window: &mut Window,
        cx: &mut Context<KeepRule>,
    ) {
        self.go_away(cx);
        let params = RuleInAPromptParams {
            session: session.clone(),
            prompt: prompt.clone(),
        };
        let looking = self
            .connection
            .update(cx, |connection, cx| connection.find_a_rule(params, cx));
        self.work = Some(cx.spawn_in(window, async move |keep, cx| {
            let Some(found) = looking.await.ok().and_then(|looked| looked.found) else {
                return;
            };
            keep.update_in(cx, |keep, window, cx| {
                let under = Under::Prompt(prompt);
                keep.ask(session, under, found.rule, found.repo, window, cx);
            })
            .ok();
        }));
    }

    pub fn ask(
        &mut self,
        session: SessionId,
        under: Under,
        rule: String,
        repo: RepoId,
        window: &mut Window,
        cx: &mut Context<KeepRule>,
    ) {
        let rule = rule.split_whitespace().collect::<Vec<_>>().join(" ");
        let field = cx.new(|cx| InputState::new(window, cx).default_value(rule));
        let events = cx.subscribe(&field, |keep, _, event, cx| match event {
            InputEvent::Change => keep.typed(cx),
            InputEvent::PressEnter { .. } => keep.keep(cx),
            InputEvent::Focus | InputEvent::Blur => cx.notify(),
        });
        self.card = Some(Card {
            session,
            under,
            field,
            repo,
            stage: Stage::Asks(None),
            shows_the_repos: false,
            ask_error: None,
            _events: events,
        });
        cx.notify();
    }

    pub fn you_go_on_typing(&mut self, cx: &mut Context<KeepRule>) {
        let still_asks = |card: &Card| matches!(card.stage, Stage::Asks(_));
        if self.card.as_ref().is_some_and(still_asks) {
            self.go_away(cx);
        }
    }

    fn go_away(&mut self, cx: &mut Context<KeepRule>) {
        self.work = None;
        if self.card.take().is_some() {
            cx.notify();
        }
    }

    fn typed(&mut self, cx: &mut Context<KeepRule>) {
        if let Some(card) = &mut self.card
            && matches!(card.stage, Stage::Asks(Some(Trouble::HasASecret)))
        {
            card.stage = Stage::Asks(None);
        }
        cx.notify();
    }

    fn show_the_repos(&mut self, shows: bool, cx: &mut Context<KeepRule>) {
        if let Some(card) = &mut self.card {
            card.shows_the_repos = shows;
            cx.notify();
        }
    }

    fn pick_the_repo(&mut self, repo: RepoId, cx: &mut Context<KeepRule>) {
        if let Some(card) = &mut self.card {
            card.repo = repo;
        }
        self.show_the_repos(false, cx);
    }

    fn keep(&mut self, cx: &mut Context<KeepRule>) {
        let Some(card) = &mut self.card else {
            return;
        };
        let rule = card.field.read(cx).value().trim().to_string();
        let can_keep = matches!(card.stage, Stage::Asks(None | Some(Trouble::CantSave(_))));
        if rule.is_empty() || !can_keep {
            return;
        }
        let params = card.params(rule);
        let keeping = self
            .connection
            .update(cx, |connection, cx| connection.keep_rule(params, cx));
        card.ask_error = None;
        card.shows_the_repos = false;
        card.stage = Stage::Saving;
        self.work = Some(cx.spawn(async move |keep, cx| {
            let kept = keeping.await;
            keep.update(cx, |keep, cx| keep.kept(kept, cx)).ok();
        }));
        cx.notify();
    }

    fn kept(&mut self, kept: Result<KeepRuleResult, CallError>, cx: &mut Context<KeepRule>) {
        let Some(card) = &mut self.card else {
            return;
        };
        card.stage = match kept {
            Ok(kept) => Stage::Kept {
                kept,
                not_undone: None,
            },
            Err(CallError::Rpc(error)) if error.code == code::HAS_A_SECRET => {
                Stage::Asks(Some(Trouble::HasASecret))
            }
            Err(error) => Stage::Asks(Some(Trouble::CantSave(error.to_string()))),
        };
        cx.notify();
    }

    fn undo(&mut self, cx: &mut Context<KeepRule>) {
        let Some(card) = &self.card else {
            return;
        };
        let Stage::Kept { kept, .. } = &card.stage else {
            return;
        };
        let params = card.params(kept.rule.clone());
        let undoing = self
            .connection
            .update(cx, |connection, cx| connection.take_back_rule(params, cx));
        self.work = Some(cx.spawn(async move |keep, cx| {
            let undone = undoing.await;
            keep.update(cx, |keep, cx| match undone {
                Ok(_) => keep.go_away(cx),
                Err(error) => keep.cant_undo(error.to_string(), cx),
            })
            .ok();
        }));
    }

    fn cant_undo(&mut self, why: String, cx: &mut Context<KeepRule>) {
        if let Some(card) = &mut self.card
            && let Stage::Kept { not_undone, .. } = &mut card.stage
        {
            *not_undone = Some(why);
            cx.notify();
        }
    }

    fn open_the_file(&self, file: &Path, cx: &mut Context<KeepRule>) {
        cx.open_with_system(file);
    }

    fn ask_an_agent(&mut self, message: String, cx: &mut Context<KeepRule>) {
        let Some(card) = &self.card else {
            return;
        };
        cx.emit(AskAnAgent {
            source: ErrorSource::BusinessKnowledge {
                session: card.session.clone(),
                repo: card.repo.clone(),
            },
            shown: ShownError {
                message,
                output: String::new(),
                at: in_your_time(&Timestamp::now().to_string(), &TimeZone::system()),
            },
            folder: None,
        });
    }

    pub fn set_ask_error(
        &mut self,
        error: Option<&(ErrorSource, String)>,
        cx: &mut Context<KeepRule>,
    ) {
        let own =
            error.filter(|(source, _)| matches!(source, ErrorSource::BusinessKnowledge { .. }));
        if let Some(card) = &mut self.card {
            card.ask_error = own.map(|(_, why)| why.clone());
            cx.notify();
        }
    }
}

impl Card {
    fn params(&self, rule: String) -> KeepRuleParams {
        KeepRuleParams {
            session: self.session.clone(),
            repo: self.repo.clone(),
            rule,
        }
    }
}

impl Trouble {
    fn text(&self) -> &str {
        match self {
            Trouble::HasASecret => labels::HAS_A_SECRET,
            Trouble::CantSave(why) => why,
        }
    }
}
