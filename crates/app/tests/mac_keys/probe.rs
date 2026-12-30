use std::ops::Range;

use gpui::{
    Action, App, Bounds, ClickEvent, Context, ElementInputHandler, EntityInputHandler, FocusHandle,
    InteractiveElement, IntoElement, KeyBinding, ParentElement, Pixels, Point, Render, ScrollDelta,
    ScrollEvent, StatefulInteractiveElement, Styled, UTF16Selection, Window, canvas, div,
};
use tako_testkit::mac_keys::MAC_KEYS;

#[derive(Debug, Clone, PartialEq, Action)]
#[action(namespace = mac_keys, no_json)]
struct Pressed(&'static str);

#[derive(Debug, Clone, PartialEq)]
pub enum Arrived {
    Key(&'static str),
    Click {
        at: Point<Pixels>,
        with_command: bool,
    },
    ScrolledPixels(Point<Pixels>),
    ScrolledLines(Point<f32>),
    Text(String),
    Composed {
        text: String,
        selected: Option<Range<usize>>,
    },
    StoppedComposing,
}

pub struct Probe {
    focus: FocusHandle,
    composing: Option<String>,
    pub arrived: Vec<Arrived>,
}

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys(MAC_KEYS.map(|key| KeyBinding::new(key.keys, Pressed(key.keys), None)));
}

impl Probe {
    pub fn new(window: &mut Window, cx: &mut Context<Probe>) -> Probe {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        Probe {
            focus,
            composing: None,
            arrived: Vec::new(),
        }
    }

    pub fn place_of_text() -> Bounds<Pixels> {
        Bounds::new(
            gpui::point(gpui::px(40.), gpui::px(60.)),
            gpui::size(gpui::px(30.), gpui::px(20.)),
        )
    }

    fn note(&mut self, arrived: Arrived, cx: &mut Context<Probe>) {
        self.arrived.push(arrived);
        cx.notify();
    }

    fn click(&mut self, click: &ClickEvent, _: &mut Window, cx: &mut Context<Probe>) {
        let arrived = Arrived::Click {
            at: click.position(),
            with_command: click.modifiers().platform,
        };
        self.note(arrived, cx);
    }

    fn scroll(&mut self, scroll: &ScrollEvent, _: &mut Window, cx: &mut Context<Probe>) {
        let arrived = match scroll.delta {
            ScrollDelta::Pixels(moved) => Arrived::ScrolledPixels(moved),
            ScrollDelta::Lines(moved) => Arrived::ScrolledLines(moved),
        };
        self.note(arrived, cx);
    }
}

impl Render for Probe {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Probe>) -> impl IntoElement {
        let focus = self.focus.clone();
        let probe = cx.entity();
        let listens_for_text = canvas(
            |_, _, _| (),
            move |bounds, (), window, cx| {
                window.handle_input(&focus, ElementInputHandler::new(bounds, probe), cx);
            },
        );
        div()
            .id("probe")
            .size_full()
            .track_focus(&self.focus)
            .on_action(cx.listener(|probe, pressed: &Pressed, _, cx| {
                probe.note(Arrived::Key(pressed.0), cx);
            }))
            .on_click(cx.listener(Probe::click))
            .on_scroll(cx.listener(Probe::scroll))
            .child(listens_for_text.size_full())
    }
}

impl EntityInputHandler for Probe {
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        _: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Probe>,
    ) -> Option<String> {
        let text: Vec<u16> = self.composing.as_ref()?.encode_utf16().collect();
        String::from_utf16(text.get(range)?).ok()
    }

    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Probe>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: 0..0,
            reversed: false,
        })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Probe>) -> Option<Range<usize>> {
        let text = self.composing.as_ref()?;
        Some(0..text.encode_utf16().count())
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Probe>) {
        self.composing = None;
        self.note(Arrived::StoppedComposing, cx);
    }

    fn replace_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        text: &str,
        _: &mut Window,
        cx: &mut Context<Probe>,
    ) {
        self.composing = None;
        self.note(Arrived::Text(text.to_string()), cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        text: &str,
        selected: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Probe>,
    ) {
        self.composing = Some(text.to_string());
        let text = text.to_string();
        self.note(Arrived::Composed { text, selected }, cx);
    }

    fn bounds_for_range(
        &mut self,
        _: Range<usize>,
        _: Bounds<Pixels>,
        _: &mut Window,
        _: &mut Context<Probe>,
    ) -> Option<Bounds<Pixels>> {
        Some(Probe::place_of_text())
    }

    fn character_index_for_point(
        &mut self,
        _: Point<Pixels>,
        _: &mut Window,
        _: &mut Context<Probe>,
    ) -> Option<usize> {
        None
    }
}
