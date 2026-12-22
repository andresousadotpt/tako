use std::time::{Duration, Instant};

use gpui::{AppContext, Context, Entity, Subscription, Task};
use tako_app::terminal::{Channel, ListedTerminal, TerminalKey};
use tako_protocol::terminal::{GridSize, TerminalExit};

use super::question::Question;
use super::view::{TerminalView, ViewEvent};
use super::{ItemKey, TerminalTab};
use crate::link_state::LinkState;

const TRIES: u32 = 3;
const PAUSE_BETWEEN_TRIES: Duration = Duration::from_millis(250);
const WORKED_FOR: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChannelState {
    Waiting,
    Attaching,
    Live { since: Instant },
    Ended,
    Lost,
}

pub struct Attachment {
    pub key: TerminalKey,
    pub view: Entity<TerminalView>,
    pub channel: ChannelState,
    tries: u32,
    saw_it_run: bool,
    task: Task<()>,
    _events: Subscription,
}

impl TerminalTab {
    pub(super) fn is_lost(&self) -> bool {
        self.attachment
            .as_ref()
            .is_some_and(|attachment| attachment.channel == ChannelState::Lost)
    }

    pub(super) fn detach(&mut self) {
        self.attachment = None;
        self.forget_the_paste();
        self.told_size = None;
        self.resizing = None;
    }

    pub(super) fn follow_picked(&mut self, cx: &mut Context<TerminalTab>) {
        let picked = self.picked_terminal(cx).filter(|_| self.is_shown);
        let Some(listed) = picked else {
            return self.detach();
        };
        let is_attached = self
            .attachment
            .as_ref()
            .is_some_and(|attachment| attachment.key == listed.key);
        if !is_attached {
            self.detach();
            self.attachment = Some(self.new_attachment(&listed, cx));
        }
        let Some(attachment) = &mut self.attachment else {
            return;
        };
        attachment.saw_it_run |= listed.runs();
        if !listed.runs() {
            let view = attachment.view.clone();
            view.update(cx, |view, cx| view.hide_the_cursor(cx));
        }
        if listed.is_gone {
            attachment.channel = ChannelState::Ended;
            attachment.task = Task::ready(());
            let view = attachment.view.clone();
            view.update(cx, |view, cx| view.mute(listed.ended_in_a_crash(), cx));
            self.kept_views.insert(listed.key, view);
        } else if attachment.saw_it_run && listed.terminal.exit == Some(TerminalExit::Code(0)) {
            self.close(&ItemKey::Terminal(listed.key), cx);
        } else if attachment.channel == ChannelState::Waiting {
            self.attach(cx);
        }
    }

    fn new_attachment(&self, listed: &ListedTerminal, cx: &mut Context<TerminalTab>) -> Attachment {
        let view = self
            .kept_views
            .get(&listed.key)
            .cloned()
            .unwrap_or_else(|| cx.new(TerminalView::new));
        let key = listed.key.clone();
        let events = cx.subscribe(&view, move |tab, _, event, cx| {
            tab.on_view_event(&key, event, cx)
        });
        Attachment {
            key: listed.key.clone(),
            view,
            channel: ChannelState::Waiting,
            tries: 0,
            saw_it_run: false,
            task: Task::ready(()),
            _events: events,
        }
    }

    fn on_view_event(
        &mut self,
        key: &TerminalKey,
        event: &ViewEvent,
        cx: &mut Context<TerminalTab>,
    ) {
        let Some(attachment) = self.attachment_of(key) else {
            return;
        };
        match event {
            ViewEvent::LaidOut(size) => {
                let channel = attachment.channel;
                self.last_size = *size;
                match channel {
                    ChannelState::Waiting => self.attach(cx),
                    ChannelState::Live { .. } => self.resize(cx),
                    ChannelState::Attaching | ChannelState::Ended | ChannelState::Lost => {}
                }
            }
            ViewEvent::PasteNeedsAnswer(text) => {
                self.ask(Question::Paste { text: text.clone() }, cx);
            }
            ViewEvent::ProgramCopied { lines } => self.name_who_copied(key.clone(), *lines, cx),
            ViewEvent::ChannelClosed => self.channel_closed(cx),
        }
    }

    pub(super) fn attachment_of(&mut self, key: &TerminalKey) -> Option<&mut Attachment> {
        self.attachment
            .as_mut()
            .filter(|attachment| &attachment.key == key)
    }

    fn attach(&mut self, cx: &mut Context<TerminalTab>) {
        let is_connected = self.connection.read(cx).state() == LinkState::Connected;
        let Some(attachment) = &mut self.attachment else {
            return;
        };
        attachment.channel = ChannelState::Waiting;
        let Some(size) = attachment.view.read(cx).size().filter(|_| is_connected) else {
            return;
        };
        let key = attachment.key.clone();
        attachment.channel = ChannelState::Attaching;
        let attaching = self.connection.update(cx, |connection, cx| {
            connection.attach_terminal(key.terminal.clone(), size, cx)
        });
        attachment.task = cx.spawn(async move |tab, cx| {
            let attached = attaching.await;
            tab.update(cx, |tab, cx| tab.attached(&key, size, attached, cx))
                .ok();
        });
    }

    fn attached(
        &mut self,
        key: &TerminalKey,
        size: GridSize,
        attached: Result<Channel, String>,
        cx: &mut Context<TerminalTab>,
    ) {
        let now = cx.background_executor().now();
        let Some(attachment) = self.attachment_of(key) else {
            return;
        };
        match attached {
            Ok(channel) => {
                attachment.channel = ChannelState::Live { since: now };
                attachment
                    .view
                    .update(cx, |view, cx| view.show(channel, size, cx));
                self.told_size = Some((key.clone(), size));
                self.resize(cx);
            }
            Err(error) => {
                tracing::info!(terminal = %key.terminal.0, %error, "can't attach to a terminal");
                self.channel_closed(cx);
            }
        }
        cx.notify();
    }

    fn channel_closed(&mut self, cx: &mut Context<TerminalTab>) {
        let now = cx.background_executor().now();
        let (Some(attachment), Some(session)) = (&mut self.attachment, self.session.clone()) else {
            return;
        };
        if attachment.channel == ChannelState::Ended {
            return;
        }
        if let ChannelState::Live { since } = attachment.channel
            && now.duration_since(since) >= WORKED_FOR
        {
            attachment.tries = 0;
        }
        attachment.channel = ChannelState::Attaching;
        let listing = self
            .connection
            .update(cx, |connection, cx| connection.list_terminals(session, cx));
        attachment.task = cx.spawn(async move |tab, cx| {
            let _ = listing.await;
            let Ok(Some(pause)) = tab.update(cx, |tab, cx| tab.pause_before_next_try(cx)) else {
                return;
            };
            cx.background_executor().timer(pause).await;
            tab.update(cx, |tab, cx| tab.attach(cx)).ok();
        });
    }

    fn pause_before_next_try(&mut self, cx: &mut Context<TerminalTab>) -> Option<Duration> {
        let is_connected = self.connection.read(cx).state() == LinkState::Connected;
        let runs = self.picked_terminal(cx).is_some_and(|listed| listed.runs());
        let attachment = self.attachment.as_mut()?;
        cx.notify();
        if !is_connected {
            attachment.channel = ChannelState::Waiting;
            return None;
        }
        if !runs {
            attachment.channel = ChannelState::Ended;
            return None;
        }
        if attachment.tries == TRIES {
            attachment.channel = ChannelState::Lost;
            attachment.view.update(cx, |view, cx| view.mute(true, cx));
            return None;
        }
        attachment.tries += 1;
        Some(PAUSE_BETWEEN_TRIES * attachment.tries)
    }

    pub(super) fn try_again(&mut self, cx: &mut Context<TerminalTab>) {
        if let Some(attachment) = &mut self.attachment {
            attachment.tries = 0;
            attachment.channel = ChannelState::Waiting;
            attachment.view.update(cx, |view, cx| view.mute(false, cx));
        }
        self.attach(cx);
        self.focus_terminal(cx);
        cx.notify();
    }

    fn resize(&mut self, cx: &mut Context<TerminalTab>) {
        if self.resizing.is_some() {
            return;
        }
        self.resizing = Some(cx.spawn(async move |tab, cx| {
            while let Ok(Some(resizing)) = tab.update(cx, TerminalTab::send_new_size) {
                resizing.await;
            }
            tab.update(cx, |tab, _| tab.resizing = None).ok();
        }));
    }

    fn send_new_size(&mut self, cx: &mut Context<TerminalTab>) -> Option<Task<()>> {
        let attachment = self.attachment.as_ref()?;
        let wanted = (attachment.key.clone(), attachment.view.read(cx).size()?);
        if self.told_size.as_ref() == Some(&wanted) {
            return None;
        }
        self.told_size = Some(wanted.clone());
        let (key, size) = wanted;
        let resizing = self.connection.update(cx, |connection, cx| {
            connection.resize_terminal(key.terminal, size, cx)
        });
        Some(cx.background_spawn(async move {
            let _ = resizing.await;
        }))
    }
}
