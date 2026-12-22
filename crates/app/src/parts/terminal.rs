use std::ops::Range;

use gpui::{
    App, BorderStyle, Bounds, Edges, Font, FontFeatures, FontStyle, FontWeight, Hsla, Pixels,
    Point, Rgba, ShapedLine, SharedString, Size, StrikethroughStyle, TextAlign, TextRun,
    UnderlineStyle, Window, fill, point, px, quad, size, transparent_black,
};
use gpui_component::ActiveTheme;
use tako_protocol::terminal::{GridSize, Rgb};
use tako_terminal::{Cell, Cursor, CursorShape, LinkCells, Look, Row, Screen, Span};

use crate::theme::type_scale::TextRole;
use crate::theme::{TakoTheme, hsla};

pub(super) const ROW_HEIGHT: f32 = 18.;
const LEFT: f32 = 16.;
const TOP: f32 = 12.;
pub(super) const CURSOR_HEIGHT: f32 = 16.;
pub(super) const LINE_CURSOR: f32 = 2.;
const FAINT_OPACITY: f32 = 0.6;
const THUMB_WIDTH: f32 = 5.;
const THUMB_RIGHT: f32 = 7.;
const THUMB_MARGIN: f32 = 4.;
const SHORTEST_THUMB: f32 = 34.;
const USABLE_CELLS: f32 = 2_000.;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CursorLook {
    Filled,
    Outline,
    Hidden,
}

pub struct Source<'a> {
    pub screen: &'a Screen,
    pub link: &'a [LinkCells],
    pub channel: u32,
    pub is_muted: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pointed {
    pub cell: Cell,
    pub into_column: f32,
    pub into_row: f32,
    pub beyond: Beyond,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Beyond {
    Above,
    Inside,
    Below,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Marked {
    Nothing,
    Selection,
    Link,
}

#[derive(Clone, PartialEq)]
struct GridStyle {
    channel: u32,
    font: SharedString,
    text: Hsla,
    background: Hsla,
    selection: Hsla,
    link: Hsla,
    thumb: Hsla,
    only_color: Option<Hsla>,
    cell_width: Pixels,
}

#[derive(Default)]
struct ShapedRow {
    revision: Option<u64>,
    link: Option<Range<u16>>,
    spans: Vec<ShapedSpan>,
    selected: Option<(u16, u16)>,
}

struct ShapedSpan {
    column: u16,
    columns: u16,
    background: Option<Hsla>,
    line: ShapedLine,
}

struct ShapedCursor {
    cursor: Cursor,
    columns: u16,
    color: Hsla,
    covered: Option<ShapedLine>,
}

struct Thumb {
    top: f32,
    height: f32,
}

#[derive(Default)]
pub struct Grid {
    style: Option<GridStyle>,
    rows: Vec<ShapedRow>,
    cursor: Option<ShapedCursor>,
    thumb: Option<Thumb>,
}

pub fn row_height() -> Pixels {
    px(ROW_HEIGHT)
}

pub fn grid_size(area: Size<Pixels>, window: &Window, cx: &App) -> GridSize {
    let cell_width = f32::from(cell_width(window, cx));
    let cells = |space: f32, cell: f32| (space / cell).floor().clamp(1., USABLE_CELLS) as u16;
    GridSize {
        columns: cells(f32::from(area.width) - 2. * LEFT, cell_width),
        rows: cells(f32::from(area.height) - 2. * TOP, ROW_HEIGHT),
        cell_width: cell_width.round() as u16,
        cell_height: ROW_HEIGHT as u16,
    }
}

pub fn row_top(row: u16) -> f32 {
    TOP + ROW_HEIGHT * f32::from(row)
}

pub fn cell_width(window: &Window, cx: &App) -> Pixels {
    let text_system = window.text_system();
    let font = styled_font(cx.theme().mono_font_family.clone(), Look::default());
    let font_id = text_system.resolve_font(&font);
    let font_size = px(TextRole::Mono.style().size);
    text_system
        .ch_advance(font_id, font_size)
        .unwrap_or(font_size)
}

impl Grid {
    pub fn read(&mut self, source: Source, window: &Window, cx: &App) {
        let screen = source.screen;
        if screen.rows.is_empty() {
            return;
        }
        let palette = cx.palette();
        let style = GridStyle {
            channel: source.channel,
            font: cx.theme().mono_font_family.clone(),
            text: color_of(screen.text),
            background: color_of(screen.background),
            selection: hsla(palette.ice_strong),
            link: hsla(palette.terminal_bright_blue),
            thumb: hsla(palette.border_strong),
            only_color: source.is_muted.then(|| hsla(palette.muted)),
            cell_width: cell_width(window, cx),
        };
        if self.style.as_ref() != Some(&style) {
            self.rows.clear();
        }
        self.rows.resize_with(screen.rows.len(), ShapedRow::default);
        for (place, (shaped, row)) in self.rows.iter_mut().zip(&screen.rows).enumerate() {
            let link = link_in_row(source.link, place);
            if shaped.revision != Some(row.revision) || shaped.link != link {
                *shaped = shape_row(row, link, &style, window);
            }
        }
        self.cursor = screen
            .cursor
            .map(|cursor| shape_cursor(cursor, screen, &style, window));
        self.thumb = thumb(screen);
        self.style = Some(style);
    }

    #[cfg(test)]
    pub fn drawn_text(&self, channel: u32) -> Option<String> {
        self.style
            .as_ref()
            .filter(|style| style.channel == channel)?;
        let rows: Vec<String> = self.rows.iter().map(ShapedRow::text).collect();
        Some(rows.join("\n"))
    }

    pub fn cell_width(&self) -> Option<Pixels> {
        self.style.as_ref().map(|style| style.cell_width)
    }

    pub fn column_left(&self, column: u16) -> f32 {
        let width = self.cell_width().map_or(0., f32::from);
        LEFT + width * f32::from(column)
    }

    pub fn cell_under(
        &self,
        position: Point<Pixels>,
        area: Bounds<Pixels>,
        size: GridSize,
    ) -> Option<Pointed> {
        let place = position - area.origin - point(px(LEFT), px(TOP));
        let row = f32::from(place.y) / ROW_HEIGHT;
        let (column, into_column) = cell_and_rest(place.x / self.cell_width()?, size.columns);
        let beyond = if row < 0. {
            Beyond::Above
        } else if row >= f32::from(size.rows) {
            Beyond::Below
        } else {
            Beyond::Inside
        };
        let (row, into_row) = cell_and_rest(row, size.rows);
        Some(Pointed {
            cell: Cell { column, row },
            into_column,
            into_row,
            beyond,
        })
    }

    pub fn paint(
        &self,
        bounds: Bounds<Pixels>,
        cursor: CursorLook,
        window: &mut Window,
        cx: &mut App,
    ) {
        let Some(style) = &self.style else {
            return;
        };
        window.paint_quad(fill(bounds, style.background));
        let origin = bounds.origin + point(px(LEFT), px(TOP));
        for (place, row) in self.rows.iter().enumerate() {
            let origin = origin + point(px(0.), px(ROW_HEIGHT * place as f32));
            row.paint_background(origin, style, window);
        }
        for (place, row) in self.rows.iter().enumerate() {
            let origin = origin + point(px(0.), px(ROW_HEIGHT * place as f32));
            row.paint_text(origin, style, window, cx);
        }
        if let Some(shaped) = &self.cursor {
            shaped.paint(origin, cursor, style, window, cx);
        }
        if let Some(thumb) = &self.thumb {
            thumb.paint(bounds, style.thumb, window);
        }
    }
}

impl ShapedRow {
    #[cfg(test)]
    fn text(&self) -> String {
        let mut text = String::new();
        let mut column = 0;
        for span in &self.spans {
            let blanks = usize::from(span.column.saturating_sub(column));
            text.push_str(&" ".repeat(blanks));
            text.push_str(&span.line.text);
            column = span.column + span.columns;
        }
        text
    }

    fn paint_background(&self, origin: Point<Pixels>, style: &GridStyle, window: &mut Window) {
        let mut paint = |column: u16, columns: u16, color: Hsla| {
            let cells = cells_at(origin, column, columns, style);
            window.paint_quad(fill(cells, color));
        };
        for span in &self.spans {
            if let Some(background) = span.background {
                paint(span.column, span.columns, background);
            }
        }
        if let Some((start, end)) = self.selected {
            paint(start, end.saturating_sub(start), style.selection);
        }
    }

    fn paint_text(
        &self,
        origin: Point<Pixels>,
        style: &GridStyle,
        window: &mut Window,
        cx: &mut App,
    ) {
        for span in &self.spans {
            let cells = cells_at(origin, span.column, span.columns, style);
            paint_line(&span.line, cells.origin, window, cx);
        }
    }
}

impl ShapedCursor {
    fn paint(
        &self,
        origin: Point<Pixels>,
        look: CursorLook,
        style: &GridStyle,
        window: &mut Window,
        cx: &mut App,
    ) {
        let row = origin + point(px(0.), px(ROW_HEIGHT * f32::from(self.cursor.row)));
        let cells = cells_at(row, self.cursor.column, self.columns, style);
        let block = Bounds::new(
            cells.origin + point(px(0.), px((ROW_HEIGHT - CURSOR_HEIGHT) / 2.)),
            size(cells.size.width, px(CURSOR_HEIGHT)),
        );
        match look {
            CursorLook::Hidden => {}
            CursorLook::Outline => window.paint_quad(quad(
                block,
                px(0.),
                transparent_black(),
                Edges::all(px(1.)),
                self.color,
                BorderStyle::Solid,
            )),
            CursorLook::Filled => {
                window.paint_quad(fill(shape_inside(block, self.cursor.shape), self.color));
                if self.cursor.shape == CursorShape::Block
                    && let Some(covered) = &self.covered
                {
                    paint_line(covered, cells.origin, window, cx);
                }
            }
        }
    }
}

impl Thumb {
    fn paint(&self, bounds: Bounds<Pixels>, color: Hsla, window: &mut Window) {
        let track = f32::from(bounds.size.height) - 2. * THUMB_MARGIN;
        let height = (track * self.height).max(SHORTEST_THUMB).min(track);
        let top = THUMB_MARGIN + (track - height) * self.top;
        let left = bounds.size.width - px(THUMB_RIGHT + THUMB_WIDTH);
        let area = Bounds::new(
            bounds.origin + point(left, px(top)),
            size(px(THUMB_WIDTH), px(height)),
        );
        window.paint_quad(fill(area, color).corner_radii(px(THUMB_WIDTH / 2.)));
    }
}

fn thumb(screen: &Screen) -> Option<Thumb> {
    if screen.is_at_end() {
        return None;
    }
    let lines = screen.scroll.lines as f32;
    let shown = screen.rows.len() as f32;
    Some(Thumb {
        top: screen.scroll.first_shown as f32 / (lines - shown),
        height: shown / lines,
    })
}

fn shape_inside(block: Bounds<Pixels>, shape: CursorShape) -> Bounds<Pixels> {
    let line = px(LINE_CURSOR);
    match shape {
        CursorShape::Block => block,
        CursorShape::Bar => Bounds::new(block.origin, size(line, block.size.height)),
        CursorShape::Underline => Bounds::new(
            block.origin + point(px(0.), block.size.height - line),
            size(block.size.width, line),
        ),
    }
}

fn cells_at(row: Point<Pixels>, column: u16, columns: u16, style: &GridStyle) -> Bounds<Pixels> {
    Bounds::new(
        row + point(style.cell_width * f32::from(column), px(0.)),
        size(style.cell_width * f32::from(columns), px(ROW_HEIGHT)),
    )
}

pub(super) fn paint_line(
    line: &ShapedLine,
    origin: Point<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    let painted = line.paint(origin, px(ROW_HEIGHT), TextAlign::Left, None, window, cx);
    if painted.is_err() {
        tracing::debug!("can't paint a row of a terminal");
    }
}

fn cell_and_rest(place: f32, cells: u16) -> (u16, f32) {
    let last = f32::from(cells.saturating_sub(1));
    let cell = place.floor().clamp(0., last);
    (cell as u16, (place - cell).clamp(0., 1.))
}

fn link_in_row(link: &[LinkCells], row: usize) -> Option<Range<u16>> {
    let cells = link.iter().find(|cells| usize::from(cells.row) == row)?;
    Some(cells.columns.clone())
}

fn shape_row(row: &Row, link: Option<Range<u16>>, style: &GridStyle, window: &Window) -> ShapedRow {
    let marks = [
        (row.selected.as_ref(), Marked::Selection),
        (link.as_ref(), Marked::Link),
    ];
    let spans = row.spans.iter().flat_map(|span| pieces_of(span, &marks));
    ShapedRow {
        revision: Some(row.revision),
        spans: spans
            .map(|(span, marked)| shape_span(&span, marked, style, window))
            .collect(),
        selected: row.selected.as_ref().map(|cells| (cells.start, cells.end)),
        link,
    }
}

fn pieces_of(span: &Span, marks: &[(Option<&Range<u16>>, Marked)]) -> Vec<(Span, Marked)> {
    let marked_at = |column: u16| {
        let mark = marks
            .iter()
            .find(|(cells, _)| cells.is_some_and(|cells| cells.contains(&column)));
        mark.map_or(Marked::Nothing, |(_, marked)| *marked)
    };
    if !span.text.is_ascii() {
        return vec![(span.clone(), marked_at(span.column))];
    }
    let end = span.column + span.columns;
    let edges = marks.iter().filter_map(|(cells, _)| *cells);
    let mut cuts: Vec<u16> = edges
        .flat_map(|cells| [cells.start, cells.end])
        .filter(|cut| (span.column + 1..end).contains(cut))
        .chain([span.column, end])
        .collect();
    cuts.sort_unstable();
    cuts.dedup();
    cuts.windows(2)
        .map(|cut| (part_of(span, cut[0]..cut[1]), marked_at(cut[0])))
        .collect()
}

fn part_of(span: &Span, columns: Range<u16>) -> Span {
    let place = |column: u16| usize::from(column - span.column);
    let text = span.text.get(place(columns.start)..place(columns.end));
    Span {
        column: columns.start,
        columns: columns.end - columns.start,
        text: text.unwrap_or_default().to_string(),
        look: span.look,
    }
}

fn shape_span(span: &Span, marked: Marked, style: &GridStyle, window: &Window) -> ShapedSpan {
    let (text, background) = colors_of(span.look, style);
    let (text, look) = match marked {
        Marked::Nothing => (text, span.look),
        Marked::Selection => (style.text, span.look),
        Marked::Link => (
            style.link,
            Look {
                underline: true,
                ..span.look
            },
        ),
    };
    let shown = if span.look.hidden {
        " ".repeat(usize::from(span.columns))
    } else {
        span.text.clone()
    };
    ShapedSpan {
        column: span.column,
        columns: span.columns,
        background,
        line: shape_text(shown, look, text, style, window),
    }
}

fn colors_of(look: Look, style: &GridStyle) -> (Hsla, Option<Hsla>) {
    if let Some(only_color) = style.only_color {
        return (only_color, None);
    }
    let text = look.text.map_or(style.text, color_of);
    let background = look.background.map(color_of);
    let (text, background) = if look.inverse {
        (background.unwrap_or(style.background), Some(text))
    } else {
        (text, background)
    };
    if look.faint {
        (text.opacity(FAINT_OPACITY), background)
    } else {
        (text, background)
    }
}

fn shape_text(
    text: String,
    look: Look,
    color: Hsla,
    style: &GridStyle,
    window: &Window,
) -> ShapedLine {
    let run = TextRun {
        len: text.len(),
        font: styled_font(style.font.clone(), look),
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
    };
    let glyph_width = text.is_ascii().then_some(style.cell_width);
    let font_size = px(TextRole::Mono.style().size);
    window
        .text_system()
        .shape_line(text.into(), font_size, &[run], glyph_width)
}

pub(super) fn styled_font(family: SharedString, look: Look) -> Font {
    Font {
        family,
        features: FontFeatures::disable_ligatures(),
        fallbacks: None,
        weight: if look.bold {
            FontWeight::BOLD
        } else {
            FontWeight::NORMAL
        },
        style: if look.italic {
            FontStyle::Italic
        } else {
            FontStyle::Normal
        },
    }
}

fn shape_cursor(
    cursor: Cursor,
    screen: &Screen,
    style: &GridStyle,
    window: &Window,
) -> ShapedCursor {
    let covered = screen
        .rows
        .get(usize::from(cursor.row))
        .and_then(|row| character_at(row, cursor.column));
    let columns = covered.as_ref().map_or(1, |covered| covered.columns);
    ShapedCursor {
        cursor,
        columns,
        color: style
            .only_color
            .unwrap_or_else(|| cursor.color.map_or(style.text, color_of)),
        covered: covered
            .filter(|covered| !covered.look.hidden)
            .map(|covered| shape_text(covered.text, covered.look, style.background, style, window)),
    }
}

fn character_at(row: &Row, column: u16) -> Option<Span> {
    let span = row
        .spans
        .iter()
        .find(|span| (span.column..span.column + span.columns).contains(&column))?;
    if !span.text.is_ascii() {
        return Some(span.clone());
    }
    let place = usize::from(column - span.column);
    Some(Span {
        column,
        columns: 1,
        text: span.text.get(place..=place)?.to_string(),
        look: span.look,
    })
}

fn color_of(color: Rgb) -> Hsla {
    Rgba {
        r: f32::from(color.red) / 255.,
        g: f32::from(color.green) / 255.,
        b: f32::from(color.blue) / 255.,
        a: 1.,
    }
    .into()
}

#[cfg(test)]
mod tests {
    use tako_terminal::ScrollPosition;

    use super::*;

    fn span(column: u16, columns: u16, text: &str) -> Span {
        Span {
            column,
            columns,
            text: text.to_string(),
            look: Look::default(),
        }
    }

    fn row() -> Row {
        Row {
            spans: vec![span(0, 3, "git"), span(5, 2, "字")],
            ..Row::default()
        }
    }

    #[test]
    fn the_cursor_covers_one_character_of_a_run() {
        assert_eq!(character_at(&row(), 1), Some(span(1, 1, "i")));
        assert_eq!(character_at(&row(), 3), None);
    }

    #[test]
    fn the_cursor_covers_both_cells_of_a_wide_character() {
        assert_eq!(character_at(&row(), 5), Some(span(5, 2, "字")));
    }

    #[test]
    fn a_selection_cuts_a_run_into_pieces() {
        let run = span(2, 6, "status");
        let cells = 4..6;
        let pieces: Vec<(u16, String, bool)> = pieces_of(
            &run,
            &[(Some(&cells), Marked::Selection), (None, Marked::Link)],
        )
        .into_iter()
        .map(|(piece, marked)| (piece.column, piece.text, marked == Marked::Selection))
        .collect();
        assert_eq!(
            pieces,
            [
                (2, "st".to_string(), false),
                (4, "at".to_string(), true),
                (6, "us".to_string(), false)
            ]
        );
    }

    #[test]
    fn a_place_outside_the_grid_is_the_nearest_cell() {
        assert_eq!(cell_and_rest(2.25, 80), (2, 0.25));
        assert_eq!(cell_and_rest(-3., 80), (0, 0.));
        assert_eq!(cell_and_rest(90., 80), (79, 1.));
    }

    fn screen_at(first_shown: u64) -> Screen {
        Screen {
            rows: vec![Row::default(); 20],
            scroll: ScrollPosition {
                lines: 100,
                first_shown,
            },
            ..Screen::default()
        }
    }

    #[test]
    fn the_thumb_shows_only_when_you_scrolled_up() {
        assert!(thumb(&screen_at(80)).is_none());
        let top = thumb(&screen_at(0)).unwrap();
        assert_eq!((top.top, top.height), (0., 0.2));
        assert_eq!(thumb(&screen_at(40)).unwrap().top, 0.5);
    }
}
