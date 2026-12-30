const COMMENT: char = '#';

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Owner {
    TheFirstLine,
    Item(usize),
    TheClosingBracket,
}

pub struct Bracketed {
    pub closes_on: usize,
    pub items: usize,
    pub comments: Vec<(Owner, String)>,
}

#[derive(Default)]
struct Reader {
    depth: usize,
    quote: Option<char>,
    is_in_a_value: bool,
    has_just_closed: bool,
    is_in_an_item: bool,
    is_closed: bool,
    items: usize,
}

pub fn read(lines: &[String], first: usize, from: usize) -> Option<Bracketed> {
    let mut reader = Reader::default();
    let mut comments = Vec::new();
    for (row, line) in lines.iter().enumerate().skip(first) {
        let is_the_first_line = row == first;
        let line = &line[if is_the_first_line { from } else { 0 }..];
        let mut has_an_item_here = reader.quote.is_some();
        let mut is_after_a_space = true;
        let mut letters = line.char_indices().peekable();
        while let Some((at, letter)) = letters.next() {
            let next = letters.peek().map(|(_, next)| *next);
            if reader.quote.is_some() {
                if reader.read_quoted(letter, next) {
                    letters.next();
                }
            } else if letter.is_whitespace() {
                is_after_a_space = true;
            } else if letter == COMMENT && (is_after_a_space || reader.can_take_a_comment()) {
                let owner = reader.owner(is_the_first_line, has_an_item_here);
                comments.push((owner, line[at..].trim_end().to_string()));
                break;
            } else {
                is_after_a_space = false;
                has_an_item_here |= reader.read(letter, next)?;
            }
        }
        if reader.is_closed {
            return Some(Bracketed {
                closes_on: row,
                items: reader.items,
                comments,
            });
        }
    }
    None
}

impl Reader {
    fn read(&mut self, letter: char, next: Option<char>) -> Option<bool> {
        if self.is_closed {
            return None;
        }
        if self.depth == 0 {
            self.depth = 1;
            return (letter == '[').then_some(false);
        }
        if self.depth == 1 && matches!(letter, ',' | ']') {
            self.is_in_an_item = false;
            self.is_in_a_value = false;
            self.is_closed = letter == ']';
            return Some(false);
        }
        if !self.is_in_an_item {
            self.items += 1;
            self.is_in_an_item = true;
        }
        let starts_a_value = !self.is_in_a_value;
        let follows_a_closed_value = std::mem::take(&mut self.has_just_closed);
        self.is_in_a_value = true;
        match letter {
            '&' | '*' | '!' if starts_a_value => return None,
            '"' | '\'' if starts_a_value => self.quote = Some(letter),
            '[' | '{' => {
                self.depth += 1;
                self.is_in_a_value = false;
            }
            ']' | '}' => {
                self.depth -= 1;
                self.has_just_closed = true;
            }
            ',' => self.is_in_a_value = false,
            ':' => {
                let is_after_the_key = follows_a_closed_value || next.is_none_or(ends_a_key);
                self.is_in_a_value = !is_after_the_key;
            }
            _ => {}
        }
        Some(true)
    }

    fn read_quoted(&mut self, letter: char, next: Option<char>) -> bool {
        let is_escape = match self.quote {
            Some('"') => letter == '\\',
            _ => letter == '\'' && next == Some('\''),
        };
        if !is_escape && self.quote == Some(letter) {
            self.quote = None;
            self.has_just_closed = true;
        }
        is_escape
    }

    fn can_take_a_comment(&self) -> bool {
        !self.is_in_a_value || self.has_just_closed
    }

    fn owner(&self, is_the_first_line: bool, has_an_item_here: bool) -> Owner {
        if self.is_closed {
            Owner::TheClosingBracket
        } else if self.depth > 1 || has_an_item_here {
            Owner::Item(self.items - 1)
        } else if is_the_first_line {
            Owner::TheFirstLine
        } else {
            Owner::Item(self.items)
        }
    }
}

fn ends_a_key(next: char) -> bool {
    next.is_whitespace() || matches!(next, ',' | '[' | ']' | '{' | '}')
}
