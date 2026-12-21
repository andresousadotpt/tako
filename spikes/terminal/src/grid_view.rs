use std::borrow::Cow;
use std::cell::RefCell;
use std::rc::Rc;

use gpui::{
    App, Bounds, Context, FocusHandle, Font, FontStyle, FontWeight, Hsla, InteractiveElement,
    IntoElement, KeyDownEvent, ParentElement, Pixels, Render, Rgba, ShapedLine, Size,
    StrikethroughStyle, Styled, TextAlign, TextRun, UnderlineStyle, Window, canvas, div, fill,
    font, point, px, size,
};

use crate::screen::{BACKGROUND, FOREGROUND, GridSize, Look, Rgb, Screen, Span};

const FONT_FILE: &[u8] =
    include_bytes!("../../../assets/fonts/jetbrains-mono/JetBrainsMono-Regular.ttf");
const FONT_NAME: &str = "JetBrains Mono";
const FONT_SIZE: Pixels = px(13.);
const ROW_HEIGHT: Pixels = px(18.);
const FAINT_OPACITY: f32 = 0.6;
const CURSOR_OPACITY: f32 = 0.5;

pub type SharedScreen = Rc<RefCell<Screen>>;
type OnKey = Rc<dyn Fn(&str)>;
type OnPaint = Rc<dyn Fn(&Screen, &mut Window)>;

pub struct GridView {
    pub screen: SharedScreen,
    pub on_key: OnKey,
    pub on_paint: OnPaint,
    pub focus: FocusHandle,
}

impl GridView {
    pub fn new(
        screen: SharedScreen,
        on_key: OnKey,
        on_paint: OnPaint,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        Self {
            screen,
            on_key,
            on_paint,
            focus,
        }
    }
}

impl Render for GridView {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let shaped_screen = self.screen.clone();
        let painted_screen = self.screen.clone();
        let on_key = self.on_key.clone();
        let on_paint = self.on_paint.clone();
        div()
            .size_full()
            .track_focus(&self.focus)
            .on_key_down(move |event: &KeyDownEvent, _, _| {
                if let Some(text) = &event.keystroke.key_char {
                    on_key(text);
                }
            })
            .child(
                canvas(
                    move |_, window, cx| shape_rows(&shaped_screen.borrow(), window, cx),
                    move |bounds, rows, window, cx| {
                        let screen = painted_screen.borrow();
                        paint_grid(&screen, &rows, bounds, window, cx);
                        on_paint(&screen, window);
                    },
                )
                .size_full(),
            )
    }
}

pub fn load_font(cx: &mut App) {
    cx.text_system()
        .add_fonts(vec![Cow::Borrowed(FONT_FILE)])
        .expect("can't load the font");
}

pub fn grid_pixels(grid: GridSize, cx: &App) -> Size<Pixels> {
    let cell = cell_width(cx);
    size(
        cell * f32::from(grid.columns),
        ROW_HEIGHT * f32::from(grid.rows),
    )
}

fn cell_width(cx: &App) -> Pixels {
    let text_system = cx.text_system();
    let font_id = text_system.resolve_font(&font(FONT_NAME));
    text_system
        .ch_advance(font_id, FONT_SIZE)
        .expect("can't measure the font")
}

fn shape_rows(screen: &Screen, window: &Window, cx: &App) -> Vec<Vec<ShapedLine>> {
    let cell = cell_width(cx);
    screen
        .rows
        .iter()
        .map(|row| {
            row.iter()
                .map(|span| shape_span(span, cell, window))
                .collect()
        })
        .collect()
}

fn shape_span(span: &Span, cell: Pixels, window: &Window) -> ShapedLine {
    let glyph_width = if span.columns == span.text.len() {
        cell
    } else {
        cell * span.columns as f32
    };
    let run = text_run(span.text.len(), span.look);
    window
        .text_system()
        .shape_line(span.text.clone(), FONT_SIZE, &[run], Some(glyph_width))
}

fn text_run(length: usize, look: Look) -> TextRun {
    let mut color = hsla(look.foreground.unwrap_or(FOREGROUND));
    if look.faint {
        color = color.opacity(FAINT_OPACITY);
    }
    TextRun {
        len: length,
        font: styled_font(look),
        color,
        background_color: None,
        underline: look.underline.then_some(UnderlineStyle {
            thickness: px(1.),
            color: Some(color),
            wavy: false,
        }),
        strikethrough: look.strikethrough.then_some(StrikethroughStyle {
            thickness: px(1.),
            color: Some(color),
        }),
    }
}

fn styled_font(look: Look) -> Font {
    let mut styled = font(FONT_NAME);
    if look.bold {
        styled.weight = FontWeight::BOLD;
    }
    if look.italic {
        styled.style = FontStyle::Italic;
    }
    styled
}

fn paint_grid(
    screen: &Screen,
    rows: &[Vec<ShapedLine>],
    bounds: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    let cell = cell_width(cx);
    window.paint_quad(fill(bounds, hsla(BACKGROUND)));
    let origin_of = |row: usize, column: usize| {
        bounds.origin + point(cell * column as f32, ROW_HEIGHT * row as f32)
    };
    for (row, spans) in screen.rows.iter().enumerate() {
        for span in spans {
            if let Some(background) = span.look.background {
                let area = size(cell * span.columns as f32, ROW_HEIGHT);
                let quad = Bounds::new(origin_of(row, span.column), area);
                window.paint_quad(fill(quad, hsla(background)));
            }
        }
    }
    for (row, (spans, lines)) in screen.rows.iter().zip(rows).enumerate() {
        for (span, line) in spans.iter().zip(lines) {
            let origin = origin_of(row, span.column);
            line.paint(origin, ROW_HEIGHT, TextAlign::Left, None, window, cx)
                .expect("can't paint a row");
        }
    }
    if let Some(cursor) = screen.cursor {
        let block = Bounds::new(origin_of(cursor.row, cursor.column), size(cell, ROW_HEIGHT));
        window.paint_quad(fill(block, hsla(FOREGROUND).opacity(CURSOR_OPACITY)));
    }
}

fn hsla(color: Rgb) -> Hsla {
    Rgba {
        r: f32::from(color.red) / 255.,
        g: f32::from(color.green) / 255.,
        b: f32::from(color.blue) / 255.,
        a: 1.,
    }
    .into()
}
