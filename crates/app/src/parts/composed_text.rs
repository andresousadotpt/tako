use gpui::{App, Bounds, Hsla, Pixels, Point, ShapedLine, TextRun, Window, fill, point, px, size};
use gpui_component::ActiveTheme;
use tako_terminal::Look;

use crate::parts::terminal::{CURSOR_HEIGHT, LINE_CURSOR, ROW_HEIGHT, paint_line, styled_font};
use crate::theme::type_scale::TextRole;
use crate::theme::{TakoTheme, hsla};

const AFTER_THE_TEXT: f32 = 2.;
const UNDERLINE: f32 = 1.5;

pub struct ComposedText {
    line: ShapedLine,
    text: Hsla,
    background: Hsla,
}

impl ComposedText {
    pub fn shape(text: String, window: &Window, cx: &App) -> ComposedText {
        let palette = cx.palette();
        let color = hsla(palette.text);
        let run = TextRun {
            len: text.len(),
            font: styled_font(cx.theme().mono_font_family.clone(), Look::default()),
            color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let font_size = px(TextRole::Mono.style().size);
        ComposedText {
            line: window
                .text_system()
                .shape_line(text.into(), font_size, &[run], None),
            text: color,
            background: hsla(palette.ice),
        }
    }

    pub fn left_of(&self, byte: usize) -> Pixels {
        self.line.x_for_index(byte)
    }

    pub fn paint(&self, row: Point<Pixels>, cursor: usize, window: &mut Window, cx: &mut App) {
        let width = self.line.width() + px(AFTER_THE_TEXT);
        let block = row + point(px(0.), px((ROW_HEIGHT - CURSOR_HEIGHT) / 2.));
        let mut paint = |left: Pixels, top: Point<Pixels>, width: Pixels, height: f32, color| {
            let area = Bounds::new(top + point(left, px(0.)), size(width, px(height)));
            window.paint_quad(fill(area, color));
        };
        paint(px(0.), block, width, CURSOR_HEIGHT, self.background);
        let under = row + point(px(0.), px(ROW_HEIGHT - UNDERLINE));
        paint(px(0.), under, width, UNDERLINE, self.text);
        let cursor_left = if cursor < self.line.len() {
            self.left_of(cursor)
        } else {
            width + px(AFTER_THE_TEXT)
        };
        paint(
            cursor_left,
            block,
            px(LINE_CURSOR),
            CURSOR_HEIGHT,
            self.text,
        );
        paint_line(&self.line, row, window, cx);
    }
}
