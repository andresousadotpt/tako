mod ledger;
mod numbers;
mod octopus;
mod pet;
mod rows;
mod view;

use std::sync::Arc;

use gpui::{Context, Entity, EventEmitter, Image, Subscription, Task};
use jiff::ZonedDateTime;
use jiff::civil::Date;
use tako_protocol::CallError;
use tako_protocol::learner::LearnerDebtResult;
use tako_protocol::progress::ProgressMonthResult;

use self::octopus::octopus;
pub use self::rows::ToClear;
use self::rows::{ShownRow, rows_of, with_the_cleared};
use crate::connection::{Connection, ConnectionEvent};
use crate::link_state::LinkState;

pub struct Start(pub ToClear);

enum Part<T> {
    NotRead,
    Read(T),
    Failed(String),
}

struct Month {
    numbers: ProgressMonthResult,
    first_day: Date,
    pet: Arc<Image>,
}

pub struct ProgressPage {
    connection: Entity<Connection>,
    month: Part<Month>,
    ledger: Part<Vec<ShownRow>>,
    seen: Vec<ShownRow>,
    gone: Vec<ToClear>,
    is_open: bool,
    left_to_clear_one: bool,
    shows_every_row: bool,
    asked: Option<(u64, Date)>,
    counting: Task<()>,
    listing: Task<()>,
    _subscriptions: [Subscription; 2],
}

impl EventEmitter<Start> for ProgressPage {}

impl Month {
    fn of(numbers: ProgressMonthResult) -> Month {
        Month {
            first_day: numbers.first_day.parse().unwrap_or_else(|_| today()),
            pet: octopus(&numbers.pet),
            numbers,
        }
    }
}

impl ProgressPage {
    pub fn new(connection: Entity<Connection>, cx: &mut Context<ProgressPage>) -> ProgressPage {
        let subscriptions = [
            cx.observe(&connection, |page, _, cx| page.read(cx)),
            cx.subscribe(&connection, |page, _, event, cx| {
                let can_change_the_page = matches!(
                    event,
                    ConnectionEvent::LearnerChanged
                        | ConnectionEvent::PracticeChanged(_)
                        | ConnectionEvent::PullRequestsChanged
                );
                if page.is_open && can_change_the_page {
                    page.count_the_month(cx);
                    page.list_the_ledger(cx);
                }
            }),
        ];
        ProgressPage {
            connection,
            month: Part::NotRead,
            ledger: Part::NotRead,
            seen: Vec::new(),
            gone: Vec::new(),
            is_open: false,
            left_to_clear_one: false,
            shows_every_row: false,
            asked: None,
            counting: Task::ready(()),
            listing: Task::ready(()),
            _subscriptions: subscriptions,
        }
    }

    pub fn open(&mut self, cx: &mut Context<ProgressPage>) {
        if self.is_open {
            return;
        }
        self.is_open = true;
        self.left_to_clear_one = false;
        self.asked = None;
        self.read(cx);
        cx.notify();
    }

    pub fn close(&mut self) {
        if !self.is_open {
            return;
        }
        self.is_open = false;
        self.shows_every_row = false;
        if !self.left_to_clear_one {
            self.seen.clear();
            self.gone.clear();
        }
        self.month = Part::NotRead;
        self.ledger = Part::NotRead;
    }

    pub fn the_code_is_gone(&mut self, what: ToClear, cx: &mut Context<ProgressPage>) {
        self.gone.push(what);
        cx.notify();
    }

    pub fn start(&mut self, cx: &mut Context<ProgressPage>) {
        let Some(oldest) = self.oldest() else { return };
        self.left_to_clear_one = true;
        cx.emit(Start(oldest));
    }

    fn oldest(&self) -> Option<ToClear> {
        let Part::Read(rows) = &self.ledger else {
            return None;
        };
        let open = rows.iter().filter(|shown| !shown.is_cleared);
        open.filter_map(|shown| shown.row.to_clear())
            .find(|what| !self.gone.contains(what))
    }

    fn read(&mut self, cx: &mut Context<ProgressPage>) {
        let connection = self.connection.read(cx);
        if !self.is_open || connection.state() != LinkState::Connected {
            return;
        }
        let asked = Some((connection.generation(), today()));
        if self.asked != asked {
            self.asked = asked;
            self.count_the_month(cx);
            self.list_the_ledger(cx);
        }
    }

    fn count_the_month(&mut self, cx: &mut Context<ProgressPage>) {
        let counting = self
            .connection
            .update(cx, |connection, cx| connection.progress_month(cx));
        self.counting = cx.spawn(async move |page, cx| {
            let counted = counting.await;
            page.update(cx, |page, cx| {
                match counted {
                    Ok(numbers) => page.month = Part::Read(Month::of(numbers)),
                    Err(CallError::Closed) => {}
                    Err(error) => page.month = Part::Failed(error.to_string()),
                }
                cx.notify();
            })
            .ok();
        });
    }

    fn list_the_ledger(&mut self, cx: &mut Context<ProgressPage>) {
        let listing = self
            .connection
            .update(cx, |connection, cx| connection.learner_debt(cx));
        self.listing = cx.spawn(async move |page, cx| {
            let listed = listing.await;
            page.update(cx, |page, cx| {
                match listed {
                    Ok(debt) => page.show_the_ledger(&debt),
                    Err(CallError::Closed) => {}
                    Err(error) => page.ledger = Part::Failed(error.to_string()),
                }
                cx.notify();
            })
            .ok();
        });
    }

    fn show_the_ledger(&mut self, debt: &LearnerDebtResult) {
        let rows = with_the_cleared(rows_of(debt), &self.seen);
        self.seen.clone_from(&rows);
        self.ledger = Part::Read(rows);
    }
}

fn today() -> Date {
    ZonedDateTime::now().date()
}
