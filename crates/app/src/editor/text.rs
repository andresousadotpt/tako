use std::borrow::Cow;

const BYTE_ORDER_MARK: &[u8] = b"\xEF\xBB\xBF";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineEnds {
    Unix,
    Windows,
    Mixed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Text {
    pub text: String,
    pub format: Format,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Format {
    pub line_ends: LineEnds,
    pub has_byte_order_mark: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotText {
    Binary,
    OtherEncoding,
}

impl Text {
    pub fn read(bytes: Vec<u8>) -> Result<Text, NotText> {
        if bytes.contains(&0) {
            return Err(NotText::Binary);
        }
        let has_byte_order_mark = bytes.starts_with(BYTE_ORDER_MARK);
        let mut text = String::from_utf8(bytes).map_err(|_| NotText::OtherEncoding)?;
        if has_byte_order_mark {
            text.drain(..BYTE_ORDER_MARK.len());
        }
        let line_ends = LineEnds::of(&text);
        if line_ends == LineEnds::Windows {
            text = text.replace("\r\n", "\n");
        }
        Ok(Text {
            text,
            format: Format {
                line_ends,
                has_byte_order_mark,
            },
        })
    }
}

impl LineEnds {
    fn of(text: &str) -> LineEnds {
        let all = text.matches('\n').count();
        match text.matches("\r\n").count() {
            0 => LineEnds::Unix,
            windows if windows == all => LineEnds::Windows,
            _ => LineEnds::Mixed,
        }
    }

    fn put_in(self, text: &str) -> Cow<'_, str> {
        match self {
            LineEnds::Mixed => Cow::Borrowed(text),
            LineEnds::Unix if !text.contains("\r\n") => Cow::Borrowed(text),
            LineEnds::Unix => Cow::Owned(text.replace("\r\n", "\n")),
            LineEnds::Windows => Cow::Owned(text.replace("\r\n", "\n").replace('\n', "\r\n")),
        }
    }
}

impl Format {
    pub const OF_A_NEW_FILE: Format = Format {
        line_ends: LineEnds::Unix,
        has_byte_order_mark: false,
    };

    pub fn bytes_of(self, text: &str) -> Vec<u8> {
        let mark = if self.has_byte_order_mark {
            BYTE_ORDER_MARK
        } else {
            &[]
        };
        [mark, self.line_ends.put_in(text).as_bytes()].concat()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_with_no_edit_gets_the_same_bytes() {
        let files: [&[u8]; 8] = [
            b"",
            b"one\ntwo\n",
            b"no last line break",
            b"one\r\ntwo\r\n",
            b"one\r\ntwo\nthree\r\n",
            b"\xEF\xBB\xBFone\r\ntwo",
            b"\xEF\xBB\xBF",
            b"a lone \r stays\n",
        ];
        for bytes in files {
            let read = Text::read(bytes.to_vec()).unwrap();
            assert_eq!(read.format.bytes_of(&read.text), bytes);
        }
    }

    #[test]
    fn the_editor_sees_one_kind_of_line_end() {
        let read = Text::read(b"\xEF\xBB\xBFone\r\ntwo\r\n".to_vec()).unwrap();
        assert_eq!(read.text, "one\ntwo\n");
        assert_eq!(read.format.line_ends, LineEnds::Windows);
    }

    #[test]
    fn a_new_line_and_a_pasted_one_get_the_line_ends_of_the_file() {
        let windows = Text::read(b"one\r\n".to_vec()).unwrap().format;
        assert_eq!(windows.bytes_of("one\ntwo\r\n"), b"one\r\ntwo\r\n");
        let unix = Text::read(b"one\n".to_vec()).unwrap().format;
        assert_eq!(unix.bytes_of("one\ntwo\r\n"), b"one\ntwo\n");
    }

    #[test]
    fn a_mixed_file_is_not_changed() {
        let mixed = Text::read(b"one\r\ntwo\n".to_vec()).unwrap().format;
        assert_eq!(
            mixed.bytes_of("one\r\ntwo\nthree\n"),
            b"one\r\ntwo\nthree\n"
        );
    }

    #[test]
    fn bytes_that_are_not_text_are_refused() {
        assert_eq!(Text::read(vec![1, 0, 2]), Err(NotText::Binary));
        assert_eq!(Text::read(vec![0xE9, b'a']), Err(NotText::OtherEncoding));
    }
}
