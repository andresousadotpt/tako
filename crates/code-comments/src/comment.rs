use std::ops::Range;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Comment {
    pub start: usize,
    pub text: String,
}

impl Comment {
    pub fn at(source: &str, range: Range<usize>) -> Comment {
        Comment {
            start: range.start,
            text: source[range].trim_end().to_string(),
        }
    }

    pub fn moved_by(self, bytes: usize) -> Comment {
        Comment {
            start: self.start + bytes,
            ..self
        }
    }

    pub fn line_in(&self, source: &str) -> usize {
        source[..self.start].matches('\n').count() + 1
    }
}
