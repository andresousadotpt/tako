use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use futures::StreamExt;
use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender};
use gpui::{
    BoxShadow, Context, EventEmitter, FocusHandle, Hsla, InteractiveElement, IntoElement,
    KeyDownEvent, MouseButton, ParentElement, Pixels, Render, ScrollEvent, Size,
    StatefulInteractiveElement, Styled, Task, WeakEntity, Window, canvas, div, point, px,
};
use tako_app::terminal::{Channel, Command, Event, LiveTerminal};
use tako_protocol::terminal::{GridSize, TerminalColors};
use tako_terminal::Scroll;

use super::keys;
use crate::actions::PasteIntoTerminal;
use crate::labels;
use crate::parts::terminal::{CursorLook, Grid, Source, grid_size, row_height};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{self, TakoTheme, hsla};

pub const KEY_CONTEXT: &str = "Terminal";
const BLINK: Duration = Duration::from_millis(500);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ViewEvent {
    LaidOut(GridSize),
    PasteNeedsAnswer(String),
    ChannelClosed,
}

impl EventEmitter<ViewEvent> for TerminalView {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CursorPlace {
    row: u16,
    column: u16,
}

pub struct Drawn {
    pub cursor: Option<CursorPlace>,
    pub at: Instant,
}

pub struct TerminalView {
    live: Option<LiveTerminal>,
    channel: u32,
    grid: Rc<RefCell<Grid>>,
    size: Option<GridSize>,
    colors: Option<TerminalColors>,
    focus: FocusHandle,
    told_focus: bool,
    is_muted: bool,
    has_ended: bool,
    drawn_cursor: Option<CursorPlace>,
    drawn: Option<UnboundedSender<Drawn>>,
    wheel: Pixels,
    cursor_is_on: bool,
    blink: Option<Task<()>>,
    events: Task<()>,
}

impl TerminalView {
    pub fn new(cx: &mut Context<TerminalView>) -> TerminalView {
        TerminalView {
            live: None,
            channel: 0,
            grid: Rc::default(),
            size: None,
            colors: None,
            focus: cx.focus_handle(),
            told_focus: false,
            is_muted: false,
            has_ended: false,
            drawn_cursor: None,
            drawn: None,
            wheel: Pixels::ZERO,
            cursor_is_on: true,
            blink: None,
            events: Task::ready(()),
        }
    }

    pub fn focus_handle(&self) -> &FocusHandle {
        &self.focus
    }

    pub fn size(&self) -> Option<GridSize> {
        self.size
    }

    #[cfg(test)]
    pub fn live(&self) -> Option<&LiveTerminal> {
        self.live.as_ref()
    }

    pub fn show(
        &mut self,
        channel: Channel,
        attached_at: GridSize,
        cx: &mut Context<TerminalView>,
    ) {
        let colors = theme::terminal_colors(cx);
        match LiveTerminal::start(channel, colors) {
            Ok((live, events)) => {
                if let Some(size) = self.size.filter(|size| *size != attached_at) {
                    live.send(Command::Resize(size));
                }
                self.colors = Some(colors);
                self.told_focus = false;
                self.live = Some(live);
                self.channel += 1;
                self.events = follow(events, cx);
            }
            Err(error) => {
                tracing::warn!(%error, "can't show a terminal");
                cx.emit(ViewEvent::ChannelClosed);
            }
        }
        cx.notify();
    }

    pub fn mute(&mut self, is_muted: bool, cx: &mut Context<TerminalView>) {
        if self.is_muted != is_muted {
            self.is_muted = is_muted;
            cx.notify();
        }
    }

    pub fn hide_the_cursor(&mut self, cx: &mut Context<TerminalView>) {
        if !self.has_ended {
            self.has_ended = true;
            cx.notify();
        }
    }

    pub fn tell_when_drawn(&mut self, drawn: UnboundedSender<Drawn>) {
        self.drawn = Some(drawn);
    }

    pub fn drawn_cursor(&self) -> Option<CursorPlace> {
        self.drawn_cursor
    }

    pub fn paste(&mut self, text: String, confirmed: bool) {
        self.send(Command::Paste { text, confirmed });
    }

    fn send(&self, command: Command) {
        if let Some(live) = &self.live {
            live.send(command);
        }
    }

    fn on_event(&mut self, event: Event, cx: &mut Context<TerminalView>) {
        match event {
            Event::Changed => cx.notify(),
            Event::PasteNeedsAnswer(text) => cx.emit(ViewEvent::PasteNeedsAnswer(text)),
            Event::OutputEnded | Event::CantRestore => cx.emit(ViewEvent::ChannelClosed),
        }
    }

    fn laid_out(&mut self, area: Size<Pixels>, window: &Window, cx: &mut Context<TerminalView>) {
        let size = grid_size(area, window, cx);
        if self.size.replace(size) != Some(size) {
            self.send(Command::Resize(size));
            cx.emit(ViewEvent::LaidOut(size));
        }
    }

    fn follow_theme(&mut self, cx: &Context<TerminalView>) {
        let colors = theme::terminal_colors(cx);
        if self.live.is_some() && self.colors.replace(colors) != Some(colors) {
            self.send(Command::SetColors(colors));
        }
    }

    fn follow_focus(&mut self, window: &Window) -> bool {
        let is_focused = self.focus.is_focused(window) && window.is_window_active();
        if self.live.is_some() && self.told_focus != is_focused {
            self.told_focus = is_focused;
            self.send(Command::Focus(is_focused));
        }
        is_focused
    }

    fn keep_blinking(&mut self, blinks: bool, cx: &mut Context<TerminalView>) {
        if !blinks {
            self.blink = None;
            self.cursor_is_on = true;
        } else if self.blink.is_none() {
            self.blink = Some(cx.spawn(async move |view, cx| {
                loop {
                    cx.background_executor().timer(BLINK).await;
                    let turned = view.update(cx, |view, cx| {
                        view.cursor_is_on = !view.cursor_is_on;
                        cx.notify();
                    });
                    if turned.is_err() {
                        return;
                    }
                }
            }));
        }
    }

    fn on_key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<TerminalView>) {
        let Some(press) = keys::press_of(event) else {
            return;
        };
        self.blink = None;
        self.cursor_is_on = true;
        self.send(Command::Key(press));
        cx.stop_propagation();
    }

    fn on_paste(&mut self, _: &PasteIntoTerminal, _: &mut Window, cx: &mut Context<TerminalView>) {
        let copied = cx.read_from_clipboard().and_then(|item| item.text());
        if let Some(text) = copied.filter(|text| !text.is_empty()) {
            self.paste(text, false);
        }
    }

    fn on_wheel(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<TerminalView>) {
        let row = row_height();
        self.wheel += event.delta.pixel_delta(row).y;
        let lines = (self.wheel / row).trunc();
        if lines != 0. {
            self.wheel -= row * lines;
            self.send(Command::Wheel(-(lines as isize)));
        }
        cx.stop_propagation();
    }

    fn go_to_the_end(&mut self) {
        self.send(Command::Scroll(Scroll::Bottom));
    }

    fn cursor_look(&self, is_focused: bool) -> CursorLook {
        match (is_focused, self.cursor_is_on) {
            _ if self.is_muted || self.has_ended => CursorLook::Hidden,
            (false, _) => CursorLook::Outline,
            (true, true) => CursorLook::Filled,
            (true, false) => CursorLook::Hidden,
        }
    }

    fn end_button(&self, cx: &Context<TerminalView>) -> impl IntoElement {
        let palette = cx.palette();
        let hover = hsla(palette.fill);
        div()
            .id("go-to-the-end")
            .debug_selector(|| "go-to-the-end".to_string())
            .absolute()
            .right(px(28.))
            .bottom(px(16.))
            .flex()
            .items_center()
            .gap(px(10.))
            .h(px(26.))
            .px(px(11.))
            .rounded(px(13.))
            .border_1()
            .border_color(hsla(palette.border))
            .bg(hsla(palette.raised))
            .shadow(vec![BoxShadow {
                color: Hsla::black().opacity(palette.shadow_alpha),
                offset: point(px(0.), px(8.)),
                blur_radius: px(24.),
                spread_radius: px(0.),
                inset: false,
            }])
            .text_role(TextRole::Detail, cx)
            .text_color(hsla(palette.text_soft))
            .cursor_pointer()
            .hover(move |style| style.bg(hover))
            .on_click(cx.listener(|view, _, _, _| view.go_to_the_end()))
            .child(labels::GO_TO_THE_END)
            .child(div().text_color(hsla(palette.muted)).child("↓"))
    }
}

fn follow(mut events: UnboundedReceiver<Event>, cx: &mut Context<TerminalView>) -> Task<()> {
    cx.spawn(async move |view: WeakEntity<TerminalView>, cx| {
        while let Some(event) = events.next().await {
            if view
                .update(cx, |view, cx| view.on_event(event, cx))
                .is_err()
            {
                return;
            }
        }
    })
}

impl Render for TerminalView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<TerminalView>) -> impl IntoElement {
        self.follow_theme(cx);
        let is_focused = self.follow_focus(window);
        let (is_at_end, blinks) = self.live.as_ref().map_or((true, false), |live| {
            live.read_screen(|screen| {
                let blinks = screen.cursor.is_some_and(|cursor| cursor.blinks);
                (screen.is_at_end(), blinks)
            })
        });
        self.keep_blinking(blinks && is_focused, cx);
        let cursor = self.cursor_look(is_focused);
        let laid_out = cx.weak_entity();
        let grid = Rc::clone(&self.grid);
        div()
            .id("terminal-screen")
            .debug_selector(|| "terminal-screen".to_string())
            .relative()
            .size_full()
            .key_context(KEY_CONTEXT)
            .track_focus(&self.focus)
            .on_action(cx.listener(TerminalView::on_paste))
            .on_key_down(cx.listener(TerminalView::on_key))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|view, _, window, cx| view.focus.focus(window, cx)),
            )
            .on_scroll(cx.listener(TerminalView::on_wheel))
            .child(
                canvas(
                    move |bounds, window, cx| {
                        laid_out
                            .update(cx, |view, cx| {
                                view.laid_out(bounds.size, window, cx);
                                view.shape(window, cx);
                            })
                            .ok();
                    },
                    move |bounds, (), window, cx| {
                        grid.borrow().paint(bounds, cursor, window, cx);
                    },
                )
                .size_full(),
            )
            .children((!is_at_end).then(|| self.end_button(cx)))
    }
}

impl TerminalView {
    fn shape(&mut self, window: &Window, cx: &mut Context<TerminalView>) {
        let Some(live) = &self.live else {
            return;
        };
        let is_blank = live.read_screen(|screen| {
            let source = Source {
                screen,
                channel: self.channel,
                is_muted: self.is_muted,
            };
            self.grid.borrow_mut().read(source, window, cx);
            self.drawn_cursor = screen.cursor.map(|cursor| CursorPlace {
                row: cursor.row,
                column: cursor.column,
            });
            screen.rows.is_empty()
        });
        if !is_blank {
            self.tell_after_the_frame(cx);
        }
    }

    fn tell_after_the_frame(&self, cx: &mut Context<TerminalView>) {
        let Some(drawn) = self.drawn.clone() else {
            return;
        };
        let cursor = self.drawn_cursor;
        cx.defer(move |_| {
            let at = Instant::now();
            drawn.unbounded_send(Drawn { cursor, at }).ok();
        });
    }
}
