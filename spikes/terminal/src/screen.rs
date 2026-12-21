use gpui::SharedString;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgb {
    pub red: u8,
    pub green: u8,
    pub blue: u8,
}

pub const FOREGROUND: Rgb = Rgb {
    red: 0xd8,
    green: 0xd8,
    blue: 0xd8,
};
pub const BACKGROUND: Rgb = Rgb {
    red: 0x18,
    green: 0x18,
    blue: 0x18,
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Look {
    pub foreground: Option<Rgb>,
    pub background: Option<Rgb>,
    pub bold: bool,
    pub italic: bool,
    pub faint: bool,
    pub underline: bool,
    pub strikethrough: bool,
}

impl Look {
    fn shows_on_blanks(self) -> bool {
        self.background.is_some() || self.underline || self.strikethrough
    }

    pub fn inverted(self) -> Self {
        Self {
            foreground: Some(self.background.unwrap_or(BACKGROUND)),
            background: Some(self.foreground.unwrap_or(FOREGROUND)),
            ..self
        }
    }
}

#[derive(Clone, Debug)]
pub struct Span {
    pub column: usize,
    pub columns: usize,
    pub text: SharedString,
    pub look: Look,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Position {
    pub row: usize,
    pub column: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GridSize {
    pub columns: u16,
    pub rows: u16,
}

pub struct Screen {
    pub rows: Vec<Vec<Span>>,
    pub cursor: Option<Position>,
}

impl Screen {
    pub fn new(size: GridSize) -> Self {
        Self {
            rows: vec![Vec::new(); usize::from(size.rows)],
            cursor: None,
        }
    }

    pub fn char_at(&self, position: Position) -> Option<char> {
        let spans = self.rows.get(position.row)?;
        let span = spans
            .iter()
            .find(|span| (span.column..span.column + span.columns).contains(&position.column))?;
        span.text.chars().nth(position.column - span.column)
    }

    pub fn shows_typed(&self, key: &str, before: Position) -> bool {
        let after = Position {
            column: before.column + 1,
            ..before
        };
        self.cursor == Some(after) && self.char_at(before) == key.chars().next()
    }

    pub fn row_text(&self, row: usize) -> String {
        let mut text = String::new();
        let mut column = 0;
        for span in &self.rows[row] {
            text.extend(std::iter::repeat_n(' ', span.column - column));
            text.push_str(&span.text);
            column = span.column + span.columns;
        }
        text
    }

    pub fn text(&self) -> String {
        (0..self.rows.len())
            .map(|row| self.row_text(row) + "\n")
            .collect()
    }
}

#[derive(Default)]
pub struct RowBuilder {
    spans: Vec<Span>,
    text: String,
    column: usize,
    columns: usize,
    look: Look,
}

impl RowBuilder {
    pub fn push(&mut self, column: usize, columns: usize, text: &str, look: Look) {
        let stands_alone = columns > 1 || !text.is_ascii();
        if stands_alone || look != self.look || column != self.column + self.columns {
            self.close_span();
        }
        if self.text.is_empty() {
            self.column = column;
            self.columns = 0;
            self.look = look;
        }
        self.text.push_str(text);
        self.columns += columns;
        if stands_alone {
            self.close_span();
        }
    }

    pub fn finish(mut self) -> Vec<Span> {
        self.close_span();
        self.spans
    }

    fn close_span(&mut self) {
        let mut text = std::mem::take(&mut self.text);
        if !self.look.shows_on_blanks() {
            let trimmed = text.trim_end_matches(' ').len();
            self.columns -= text.len() - trimmed;
            text.truncate(trimmed);
        }
        if !text.is_empty() {
            self.spans.push(Span {
                column: self.column,
                columns: self.columns,
                text: text.into(),
                look: self.look,
            });
        }
    }
}
