mod composing;
mod copy_notice;
mod links;
mod pointer;
mod reading;

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

#[cfg(test)]
use crate::parts::terminal::row_top;
use futures::StreamExt;
use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender};
use gpui::{
    AnyWindowHandle, Bounds, ClipboardItem, Context, EventEmitter, FocusHandle, HitboxBehavior,
    InteractiveElement, IntoElement, KeyDownEvent, ParentElement, Pixels, Render, Role,
    StatefulInteractiveElement, Styled, Task, WeakEntity, Window, canvas, div, px,
};
#[cfg(test)]
use gpui::{Point, point};
use tako_app::terminal::{Channel, Command, Event, LiveTerminal};
use tako_protocol::terminal::{GridSize, TerminalColors};
#[cfg(test)]
use tako_terminal::{Cell, Link};
use tako_terminal::{Scroll, SelectStep};

use self::composing::Typing;
use self::copy_notice::CopyNotice;
use self::links::Links;
use self::pointer::Pointer;
use self::reading::SharedReading;
use super::keys;
use crate::actions::{CopyFromTerminal, PasteIntoTerminal};
use crate::labels;
use crate::parts::button::NamedButton;
use crate::parts::raised::raised;
use crate::parts::terminal::{CursorLook, Grid, Source, grid_size};
use crate::theme::type_scale::{TextRole, TextRoleExt};
use crate::theme::{self, TakoTheme, hsla};

pub const KEY_CONTEXT: &str = "Terminal";
const BLINK: Duration = Duration::from_millis(500);
const END_BUTTON_HEIGHT: f32 = 26.;
const FROM_THE_BOTTOM: f32 = 16.;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ViewEvent {
    LaidOut(GridSize),
    PasteNeedsAnswer(String),
    ProgramCopied { lines: usize },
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
    window: Option<AnyWindowHandle>,
    area: Option<Bounds<Pixels>>,
    pointer: Pointer,
    links: Links,
    typing: Typing,
    reading: SharedReading,
    copy_notice: Option<CopyNotice>,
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
            window: None,
            area: None,
            pointer: Pointer::default(),
            links: Links::default(),
            typing: Typing::default(),
            reading: Rc::default(),
            copy_notice: None,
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
    pub fn drawn_text(&self) -> Option<String> {
        self.grid.borrow().drawn_text(self.channel)
    }

    #[cfg(test)]
    pub fn place_in(&self, cell: Cell, into_column: f32) -> Option<Point<Pixels>> {
        let grid = self.grid.borrow();
        let across = f32::from(grid.cell_width()?) * into_column;
        let middle = f32::midpoint(row_top(cell.row), row_top(cell.row + 1));
        Some(self.area?.origin + point(px(grid.column_left(cell.column) + across), px(middle)))
    }

    #[cfg(test)]
    pub fn shown_link(&self) -> Option<&Link> {
        self.links.shown.as_ref()
    }

    #[cfg(test)]
    pub fn shown_notice(&self) -> Option<&str> {
        self.copy_notice.as_ref().map(CopyNotice::text)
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
                self.forget_the_pointer();
                self.forget_the_link(cx);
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
            Event::Changed => {
                self.check_the_link();
                cx.notify();
            }
            Event::SelectedText(text) => cx.write_to_clipboard(ClipboardItem::new_string(text)),
            Event::LinkFound(question, link) => self.on_link(question, link, cx),
            Event::ProgramCopied => self.copy_for_the_program(cx),
            Event::PasteNeedsAnswer(text) => cx.emit(ViewEvent::PasteNeedsAnswer(text)),
            Event::OutputEnded | Event::CantRestore => cx.emit(ViewEvent::ChannelClosed),
        }
    }

    fn laid_out(&mut self, area: Bounds<Pixels>, window: &Window, cx: &mut Context<TerminalView>) {
        self.window = Some(window.window_handle());
        if self.area.replace(area) != Some(area) && self.links.shown.is_some() {
            draw_again(cx);
        }
        let size = grid_size(area.size, window, cx);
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
        self.typing.forget_the_key();
        let Some(press) = keys::press_of(event) else {
            return;
        };
        if self.takes_text() && keys::types_text(event) {
            self.typing.press(press);
            return;
        }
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

    fn on_copy(&mut self, _: &CopyFromTerminal, _: &mut Window, _: &mut Context<TerminalView>) {
        self.send(Command::Select(SelectStep::Copy));
    }

    fn copy_for_the_program(&mut self, cx: &mut Context<TerminalView>) {
        let copied = self.live.as_ref().and_then(LiveTerminal::take_copied);
        let Some(text) = copied.filter(|_| self.has_focus_now(cx)) else {
            return;
        };
        let lines = text.lines().count();
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        cx.emit(ViewEvent::ProgramCopied { lines });
    }

    fn has_focus_now(&self, cx: &mut Context<TerminalView>) -> bool {
        let focus = self.focus.clone();
        self.window.is_some_and(|window| {
            window
                .update(cx, |_, window, _| {
                    focus.is_focused(window) && window.is_window_active()
                })
                .unwrap_or(false)
        })
    }

    fn go_to_the_end(&mut self) {
        self.send(Command::Scroll(Scroll::Bottom));
    }

    fn cursor_look(&self, is_focused: bool) -> CursorLook {
        match (is_focused, self.cursor_is_on) {
            _ if self.is_muted || self.has_ended || self.typing.is_composing() => {
                CursorLook::Hidden
            }
            (false, _) => CursorLook::Outline,
            (true, true) => CursorLook::Filled,
            (true, false) => CursorLook::Hidden,
        }
    }

    fn end_button(&self, cx: &Context<TerminalView>) -> impl IntoElement {
        let palette = cx.palette();
        let hover = hsla(palette.fill);
        raised(END_BUTTON_HEIGHT / 2., cx)
            .id("go-to-the-end")
            .button_named(labels::GO_TO_THE_END)
            .debug_selector(|| "go-to-the-end".to_string())
            .occlude()
            .absolute()
            .right(px(28.))
            .bottom(px(FROM_THE_BOTTOM))
            .items_center()
            .gap(px(10.))
            .h(px(END_BUTTON_HEIGHT))
            .px(px(11.))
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

fn draw_again(cx: &mut Context<TerminalView>) {
    let view = cx.entity();
    cx.defer(move |cx| view.update(cx, |_, cx| cx.notify()));
}

impl Render for TerminalView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<TerminalView>) -> impl IntoElement {
        self.follow_theme(cx);
        let is_focused = self.follow_focus(window);
        if !window.is_window_active() {
            self.forget_the_link(cx);
        }
        if !self.takes_text() || !self.focus.is_focused(window) {
            self.typing.stop_composing();
        }
        let (is_at_end, blinks) = self.live.as_ref().map_or((true, false), |live| {
            live.read_screen(|screen| {
                let blinks = screen.cursor.is_some_and(|cursor| cursor.blinks);
                (screen.is_at_end(), blinks)
            })
        });
        self.keep_blinking(blinks && is_focused, cx);
        let cursor = self.cursor_look(is_focused);
        let pointer = self.pointer_look(window);
        let laid_out = cx.weak_entity();
        let listening = laid_out.clone();
        let grid = Rc::clone(&self.grid);
        let view = cx.entity();
        let reading = Rc::clone(&self.reading);
        div()
            .id("terminal-screen")
            .debug_selector(|| "terminal-screen".to_string())
            .relative()
            .size_full()
            .role(Role::Terminal)
            .aria_label(labels::TERMINAL)
            .a11y_synthetic_children(move |builder| reading.borrow().tell(builder))
            .key_context(KEY_CONTEXT)
            .track_focus(&self.focus)
            .on_action(cx.listener(TerminalView::on_copy))
            .on_action(cx.listener(TerminalView::on_paste))
            .on_key_down(cx.listener(TerminalView::on_key))
            .on_modifiers_changed(cx.listener(TerminalView::on_modifiers))
            .on_scroll(cx.listener(TerminalView::on_wheel))
            .child(
                canvas(
                    move |bounds, window, cx| {
                        let composed = laid_out
                            .update(cx, |view, cx| {
                                view.laid_out(bounds, window, cx);
                                view.shape(window, cx);
                                view.read_for_voiceover(window);
                                view.placed_text(window, cx)
                            })
                            .ok()
                            .flatten();
                        let hitbox = window.insert_hitbox(bounds, HitboxBehavior::Normal);
                        (hitbox, composed)
                    },
                    move |bounds, (hitbox, composed), window, cx| {
                        grid.borrow().paint(bounds, cursor, window, cx);
                        if let Some(composed) = composed {
                            composed.paint(window, cx);
                        }
                        composing::listen(view, bounds, window, cx);
                        window.set_cursor_style(pointer, &hitbox);
                        pointer::listen(&listening, &hitbox, window);
                    },
                )
                .size_full(),
            )
            .children((!is_at_end).then(|| self.end_button(cx)))
            .children(self.shown_copy_notice(is_at_end, cx))
            .children(self.link_box(cx))
    }
}

impl TerminalView {
    fn shape(&mut self, window: &Window, cx: &mut Context<TerminalView>) {
        let Some(live) = &self.live else {
            return;
        };
        let link = self
            .link_with_its_address()
            .map_or(vec![], |link| link.cells.clone());
        let is_blank = live.read_screen(|screen| {
            let source = Source {
                screen,
                link: &link,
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
