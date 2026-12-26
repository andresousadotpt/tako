use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use gpui::prelude::FluentBuilder;
use gpui::{
    AnyElement, App, AppContext, Context, Div, Entity, EventEmitter, Focusable, InteractiveElement,
    IntoElement, ParentElement, Render, SharedString, Stateful, StatefulInteractiveElement, Styled,
    Subscription, Window, div, px,
};
use gpui_component::input::{Input, InputEvent, InputState};
use jiff::Timestamp;
use jiff::tz::TimeZone;
use tako_protocol::ask::{ErrorSource, ShownError};
use tako_protocol::git_host::HostType;
use tako_protocol::pull_request::DraftRepo;
use tako_protocol::types::SessionId;

use crate::connection::Connection;
use crate::labels::{self, push};
use crate::parts::check_box::{CheckBoxState, check_box};
use crate::parts::hidden_characters::hidden_characters_note;
use crate::parts::repo_badge::{BadgeSize, name_of_repo, repo_badge};
use crate::pull_requests::card::{
    Act, Card, Facts, PushState, Review, ReviewLine, ReviewRow, RowHead, Told, ToldTone,
};
use crate::pull_requests::draw;
use crate::pull_requests::flow::{PushFlow, Refusal};
use crate::session_view::AskAnAgent;
use crate::side_pane::SidePane;
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{TakoTheme, hsla};

const TALLEST_LIST: f32 = 400.;

pub struct ReviewCard {
    connection: Entity<Connection>,
    side_pane: Entity<SidePane>,
    session: Option<SessionId>,
    fields: BTreeMap<PathBuf, Field>,
    _connection: Subscription,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Edits {
    On,
    Paused,
    Off,
}

struct Field {
    holds: RowHead,
    input: Entity<InputState>,
    _events: Subscription,
}

impl EventEmitter<AskAnAgent> for ReviewCard {}

impl ReviewCard {
    pub fn new(
        connection: Entity<Connection>,
        side_pane: Entity<SidePane>,
        cx: &mut Context<ReviewCard>,
    ) -> ReviewCard {
        let follow = cx.observe(&connection, |_, _, cx| cx.notify());
        ReviewCard {
            connection,
            side_pane,
            session: None,
            fields: BTreeMap::new(),
            _connection: follow,
        }
    }

    pub fn show(&mut self, session: Option<SessionId>, cx: &mut Context<ReviewCard>) {
        if self.session != session {
            self.session = session;
            self.fields.clear();
            cx.notify();
        }
    }

    pub fn card(&self, cx: &App) -> Option<Card> {
        let session = self.session.as_ref()?;
        let connection = self.connection.read(cx);
        Card::of(&Facts {
            flow: connection.push_flow(session)?,
            info: connection.live_sessions().session(session)?.info(),
            pushes_are_off: connection.refuses_every_push(),
            name_of: &|repo| name_of_repo(repo, cx),
        })
    }

    fn drafted(&self, worktree: &Path, cx: &App) -> Option<DraftRepo> {
        let flow = self.connection.read(cx).push_flow(self.session.as_ref()?)?;
        let mut repos = flow.draft()?.repos.into_iter();
        repos.find(|repo| repo.worktree == worktree)
    }

    fn sync_fields(
        &mut self,
        rows: &[ReviewRow],
        window: &mut Window,
        cx: &mut Context<ReviewCard>,
    ) {
        let has_a_field =
            |row: &&ReviewRow| matches!(row.head, RowHead::Title | RowHead::CommitMessage);
        let with_a_field: Vec<&ReviewRow> = rows.iter().filter(has_a_field).collect();
        self.fields.retain(|worktree, field| {
            let mut rows = with_a_field.iter();
            rows.any(|row| row.worktree == *worktree && row.head == field.holds)
        });
        for row in with_a_field {
            let Some(repo) = self.drafted(&row.worktree, cx) else {
                continue;
            };
            let text = text_in(row.head, repo);
            match self.fields.get(&row.worktree) {
                Some(field) => {
                    let input = field.input.read(cx);
                    let is_typing = input.focus_handle(cx).is_focused(window);
                    if !is_typing && input.value().as_ref() != text {
                        field.input.clone().update(cx, |input, cx| {
                            input.set_value(text, window, cx);
                        });
                    }
                }
                None => {
                    let field = Field::new(row, text, window, cx);
                    self.fields.insert(row.worktree.clone(), field);
                }
            }
        }
    }

    fn typed(&mut self, worktree: &Path, cx: &mut Context<ReviewCard>) {
        let (Some(session), Some(field)) = (&self.session, self.fields.get(worktree)) else {
            return;
        };
        let holds = field.holds;
        let text = field.input.read(cx).value().to_string();
        let drafted = self.drafted(worktree, cx);
        if drafted.is_some_and(|repo| text_in(holds, repo) != text) {
            let (session, worktree) = (session.clone(), worktree.to_path_buf());
            self.connection.update(cx, |connection, cx| {
                if holds == RowHead::CommitMessage {
                    connection.type_a_commit_message(session, worktree, text, cx);
                } else {
                    connection.type_a_title(session, worktree, text, cx);
                }
            });
        }
    }

    fn include(&mut self, worktree: PathBuf, included: bool, cx: &mut Context<ReviewCard>) {
        if let Some(session) = self.session.clone() {
            self.connection.update(cx, |connection, cx| {
                connection.include_in_the_push(session, worktree, included, cx);
            });
        }
    }

    fn push_and_open(&mut self, review: &Review, cx: &mut Context<ReviewCard>) {
        if let Some(session) = self.session.clone() {
            let shown = review.draft.clone();
            self.connection.update(cx, |connection, cx| {
                connection.push_and_open(session, shown, cx);
            });
        }
    }

    fn act(&mut self, act: Act, message: &str, cx: &mut Context<ReviewCard>) {
        let Some(session) = self.session.clone() else {
            return;
        };
        match act {
            Act::TryAgain => self.connection.update(cx, |connection, cx| {
                connection.try_the_push_again(session, Vec::new(), cx);
            }),
            Act::PushAnyway(secrets) => self.connection.update(cx, |connection, cx| {
                connection.try_the_push_again(session, secrets, cx);
            }),
            Act::ReviewAgain => self.connection.update(cx, |connection, cx| {
                connection.review_the_push(session, cx);
            }),
            Act::Cancel => self.connection.update(cx, |connection, cx| {
                connection.cancel_the_push(session, cx);
            }),
            Act::PickTheHost {
                worktree,
                host_type,
            } => self.connection.update(cx, |connection, cx| {
                connection.pick_the_host(session, worktree, host_type, cx);
            }),
            Act::AskAboutTheHost { repo, host } => self.connection.update(cx, |connection, cx| {
                let question = Refusal::UnknownHost { repo, host };
                let ask = |flow: &mut PushFlow| flow.refuse_before_the_card(question);
                connection.change_push_flow(&session, ask, cx);
            }),
            Act::LeaveOut { repo, .. } => self.connection.update(cx, |connection, cx| {
                connection.leave_out(session, &repo, cx);
            }),
            Act::LookForARemote(worktree) => self.connection.update(cx, |connection, cx| {
                connection.look_for_a_remote(session, worktree, cx);
            }),
            Act::ShowTheChanges(worktree) => self.show_the_changes(&worktree, cx),
            Act::AskAnAgent { worktree, output } => cx.emit(AskAnAgent {
                source: ErrorSource::Push { session, worktree },
                shown: ShownError {
                    message: message.to_string(),
                    output,
                    at: labels::in_your_time(&Timestamp::now().to_string(), &TimeZone::system()),
                },
                folder: None,
            }),
        }
    }

    fn show_the_changes(&mut self, worktree: &Path, cx: &mut Context<ReviewCard>) {
        self.side_pane
            .update(cx, |pane, cx| pane.show_changes_in(worktree, cx));
        if let Some(session) = self.session.clone() {
            self.connection.update(cx, |connection, cx| {
                connection.change_push_flow(&session, |flow| flow.look_at_the_changes(), cx);
            });
        }
    }

    fn told(&self, told: Told, cx: &Context<ReviewCard>) -> Div {
        let is_busy = self.is_busy(cx);
        let title = told.title.clone();
        let buttons = told.buttons.into_iter().enumerate().map(|(place, act)| {
            let title = title.clone();
            act_button(place, &act, is_busy, cx)
                .when(!is_busy, |button| {
                    button.on_click(
                        cx.listener(move |card, _, _, cx| card.act(act.clone(), &title, cx)),
                    )
                })
                .into_any_element()
        });
        let buttons: Vec<AnyElement> = buttons
            .chain(
                told.link
                    .map(|link| draw::link(link, cx).into_any_element()),
            )
            .collect();
        draw::card(cx)
            .child(draw::title_row(told.title, told.tone, cx))
            .children(
                told.blocks
                    .iter()
                    .enumerate()
                    .map(|(place, block)| draw::block(place, block, cx)),
            )
            .children((!told.notes.is_empty()).then(|| {
                draw::notes()
                    .debug_selector(|| "push-card-note".to_string())
                    .children(
                        told.notes
                            .into_iter()
                            .map(|note| draw::note(note, cx.palette().muted, cx)),
                    )
            }))
            .children((!buttons.is_empty()).then(|| draw::buttons().children(buttons)))
    }

    fn is_busy(&self, cx: &App) -> bool {
        let connection = self.connection.read(cx);
        self.session
            .as_ref()
            .and_then(|session| connection.push_flow(session))
            .is_some_and(|flow| flow.is_busy())
    }

    fn review(&self, review: Review, cx: &Context<ReviewCard>) -> Div {
        let palette = cx.palette();
        let head = draw::title_row(review.title.clone(), ToldTone::NeedsYou, cx).child(
            div()
                .flex_none()
                .text_role(TextRole::Small, cx)
                .text_color(hsla(palette.muted))
                .child(push::ASKS_IN_EVERY_MODE),
        );
        let edits = match (review.is_off, self.is_busy(cx)) {
            (true, _) => Edits::Off,
            (false, true) => Edits::Paused,
            (false, false) => Edits::On,
        };
        let rows = review
            .rows
            .iter()
            .map(|row| self.review_row(row, edits, cx));
        let notes: Vec<Div> = review
            .notes
            .iter()
            .map(|note| draw::note(note.clone(), palette.muted, cx))
            .collect();
        let hooks = review
            .hooks_are_off
            .then(|| draw::note(push::HOOKS_ARE_OFF, palette.muted, cx).pt(px(1.)));
        let tokens = review
            .plain_text_tokens
            .iter()
            .map(|token| draw::token_in_plain_text(token, cx));
        let reason = review.reason.clone().map(|reason| {
            draw::note(reason, palette.soon, cx).debug_selector(|| "push-reason".to_string())
        });
        draw::card(cx)
            .child(head)
            .child(
                div()
                    .id("push-list")
                    .flex()
                    .flex_col()
                    .gap(px(10.))
                    .max_h(px(TALLEST_LIST))
                    .overflow_y_scroll()
                    .children(rows),
            )
            .child(
                draw::notes()
                    .children(notes)
                    .children(hooks)
                    .children(tokens)
                    .children(reason),
            )
            .child(self.review_buttons(review, cx))
    }

    fn review_buttons(&self, review: Review, cx: &Context<ReviewCard>) -> Div {
        let id = "push-and-open";
        let label = review.push.clone();
        let changed = review.changed.clone();
        let link = review.link.clone();
        let push_state = review.push_state;
        let push = match push_state {
            PushState::Off => draw::gray_button(id, label, cx),
            PushState::Ready => draw::main_button(id, label, cx),
            PushState::AfterAnotherLook => draw::other_button(id, label, cx),
        };
        let push = push.when(push_state != PushState::Off, |button| {
            button.on_click(cx.listener(move |card, _, _, cx| card.push_and_open(&review, cx)))
        });
        let show = changed.map(|worktree| {
            draw::main_button("show-the-changes", push::SHOW_THE_CHANGES, cx)
                .on_click(cx.listener(move |card, _, _, cx| card.show_the_changes(&worktree, cx)))
        });
        let cancel = draw::other_button("cancel-the-push", labels::CANCEL, cx)
            .on_click(cx.listener(|card, _, _, cx| card.act(Act::Cancel, "", cx)));
        draw::buttons()
            .children(show)
            .child(push)
            .children(link.map(|link| {
                let address = link.address;
                draw::other_button("push-card-link", link.text, cx)
                    .on_click(move |_, _, cx| cx.open_url(address))
            }))
            .child(cancel)
    }

    fn review_row(&self, row: &ReviewRow, edits: Edits, cx: &Context<ReviewCard>) -> Div {
        let palette = cx.palette();
        let name = name_of_repo(&row.repo, cx);
        let can_be_in = row.head != RowHead::CantBeIn;
        let state = match (edits, row.included) {
            _ if !can_be_in => CheckBoxState::CantBeOn,
            (Edits::Off, is_checked) => CheckBoxState::Locked { is_checked },
            (_, true) => CheckBoxState::On,
            (_, false) => CheckBoxState::Off,
        };
        let (worktree, included) = (row.worktree.clone(), !row.included);
        let check_box = check_box(id_of("include", &row.worktree), state, cx)
            .debug_selector(|| format!("include-{name}"))
            .when(edits == Edits::On && can_be_in, |check_box| {
                check_box.on_click(cx.listener(move |card, _, _, cx| {
                    card.include(worktree.clone(), included, cx);
                }))
            });
        let lines = row
            .lines
            .iter()
            .map(|line| self.review_line(row, line, edits, cx));
        let head = match row.head {
            RowHead::Title | RowHead::CommitMessage => self
                .field(row, &name, edits, cx)
                .map(IntoElement::into_any_element),
            RowHead::Name if row.included => {
                Some(draw::name_of_a_row(&name, palette.text, cx).into_any_element())
            }
            RowHead::Name | RowHead::CantBeIn => {
                Some(draw::name_of_a_row(&name, palette.faint, cx).into_any_element())
            }
        };
        div()
            .flex()
            .flex_none()
            .items_start()
            .gap_2()
            .child(div().pt(px(6.)).child(check_box))
            .child(
                div()
                    .pt(px(5.))
                    .child(repo_badge(&row.repo.0, BadgeSize::Medium, cx)),
            )
            .child(
                div().flex_1().min_w_0().pl(px(2.)).children(head).child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .pt(px(4.))
                        .pl(px(9.))
                        .children(lines),
                ),
            )
            .text_color(hsla(palette.text))
    }

    fn review_line(
        &self,
        row: &ReviewRow,
        line: &ReviewLine,
        edits: Edits,
        cx: &Context<ReviewCard>,
    ) -> AnyElement {
        let ReviewLine::CantBeIn { why, act } = line else {
            return draw::review_line(&row.worktree, line, row.included, cx);
        };
        let act = act.clone();
        let link = draw::blue_text(id_of("can-be-in", &row.worktree), act.label(), cx)
            .debug_selector(|| "can-be-in".to_string())
            .when(edits == Edits::On, |link| {
                link.on_click(cx.listener(move |card, _, _, cx| card.act(act.clone(), "", cx)))
            });
        draw::why_it_cant_be_in(why, link, cx).into_any_element()
    }

    fn field(&self, row: &ReviewRow, name: &str, edits: Edits, cx: &App) -> Option<Div> {
        let palette = cx.palette();
        let field = self.fields.get(&row.worktree)?;
        let text = match (edits == Edits::Off, row.included) {
            (true, _) => palette.muted,
            (false, true) => palette.text,
            (false, false) => palette.faint,
        };
        let fill = if edits == Edits::Off {
            palette.subtle
        } else {
            palette.background
        };
        let (selector, name_of_the_text) = match field.holds {
            RowHead::CommitMessage => (format!("commit-message-{name}"), push::COMMIT_MESSAGE),
            _ => (format!("pr-title-{name}"), push::TITLE),
        };
        let note = hidden_characters_note(
            format!("{selector}-hidden-characters"),
            labels::hidden_characters_in(name_of_the_text, &field.input.read(cx).value()),
            cx,
        );
        let text_box = div()
            .id(id_of("pr-title", &row.worktree))
            .debug_selector(move || selector)
            .flex()
            .items_center()
            .h(px(26.))
            .px(px(8.))
            .rounded(px(6.))
            .border_1()
            .border_color(hsla(palette.border))
            .bg(hsla(fill))
            .child(
                Input::new(&field.input)
                    .appearance(false)
                    .readonly(edits != Edits::On)
                    .p_0()
                    .text_role(TextRole::Body, cx)
                    .text_color(hsla(text)),
            );
        Some(
            div()
                .child(text_box)
                .children(note.map(|note| note.pt(px(4.)).pl(px(9.)))),
        )
    }
}

fn text_in(head: RowHead, repo: DraftRepo) -> String {
    if head == RowHead::CommitMessage {
        repo.commit_message
    } else {
        repo.title
    }
}

impl Field {
    fn new(
        row: &ReviewRow,
        text: String,
        window: &mut Window,
        cx: &mut Context<ReviewCard>,
    ) -> Field {
        let worktree = row.worktree.clone();
        let input = cx.new(|cx| InputState::new(window, cx).default_value(text));
        let events = cx.subscribe(&input, move |card, _, event: &InputEvent, cx| match event {
            InputEvent::Change => card.typed(&worktree, cx),
            InputEvent::Blur => cx.notify(),
            _ => {}
        });
        Field {
            holds: row.head,
            input,
            _events: events,
        }
    }
}

fn id_of(part: &str, worktree: &Path) -> SharedString {
    format!("{part}-{}", worktree.display()).into()
}

fn act_button(place: usize, act: &Act, is_busy: bool, cx: &App) -> Stateful<Div> {
    let id = match act {
        Act::TryAgain => "push-try-again",
        Act::PushAnyway(_) => "push-anyway",
        Act::ShowTheChanges(_) => "show-the-changes",
        Act::ReviewAgain => "review-again",
        Act::PickTheHost { host_type, .. } => match host_type {
            HostType::Github => "host-is-github",
            HostType::Gitlab => "host-is-gitlab",
            HostType::Other => "host-is-other",
        },
        Act::AskAboutTheHost { .. } => "ask-about-the-host",
        Act::LeaveOut { .. } => "leave-out-the-repo",
        Act::LookForARemote(_) => "look-for-a-remote",
        Act::AskAnAgent { .. } => "push-ask-an-agent",
        Act::Cancel => "cancel-the-push",
    };
    let is_an_answer = matches!(act, Act::PickTheHost { .. });
    match (place, is_busy) {
        (0, true) if !is_an_answer => draw::gray_button(id, act.label(), cx),
        (0, false) if !is_an_answer => draw::main_button(id, act.label(), cx),
        (_, true) => draw::other_button(id, act.label(), cx).text_color(hsla(cx.palette().faint)),
        (_, false) => draw::other_button(id, act.label(), cx),
    }
}

impl Render for ReviewCard {
    fn render(&mut self, window: &mut Window, cx: &mut Context<ReviewCard>) -> impl IntoElement {
        let card = match self.card(cx) {
            None => return div().into_any_element(),
            Some(Card::Told(told)) => self.told(told, cx),
            Some(Card::Review(review)) => {
                self.sync_fields(&review.rows, window, cx);
                self.review(review, cx)
            }
        };
        card.debug_selector(|| "push-card".to_string())
            .into_any_element()
    }
}
