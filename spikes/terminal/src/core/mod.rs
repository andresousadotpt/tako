mod alacritty;
mod ghostty;
mod palette;

use anyhow::{Result, bail};

use crate::screen::{GridSize, Screen};

pub const SCROLLBACK_LINES: usize = 10_000;

pub trait TerminalCore {
    fn feed(&mut self, bytes: &[u8]);
    fn refresh(&mut self, screen: &mut Screen);
    fn take_replies(&mut self) -> Vec<u8>;
    fn scrollback_lines(&self) -> usize;
    fn compress_scrollback(&mut self) -> bool;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CoreKind {
    Ghostty,
    Alacritty,
}

impl CoreKind {
    pub fn parse(name: &str) -> Result<Self> {
        match name {
            "ghostty" => Ok(Self::Ghostty),
            "alacritty" => Ok(Self::Alacritty),
            _ => bail!("unknown core: {name}. Use ghostty or alacritty"),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Ghostty => "ghostty",
            Self::Alacritty => "alacritty",
        }
    }

    pub fn create(self, size: GridSize) -> Result<Box<dyn TerminalCore>> {
        Ok(match self {
            Self::Ghostty => Box::new(ghostty::GhosttyCore::new(size)?),
            Self::Alacritty => Box::new(alacritty::AlacrittyCore::new(size)),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sample_log::LogKind;

    const SIZE: GridSize = GridSize {
        columns: 120,
        rows: 40,
    };

    fn screen_after(kind: CoreKind, chunks: &[&[u8]]) -> Screen {
        let mut core = kind.create(SIZE).expect("can't create the core");
        let mut screen = Screen::new(SIZE);
        for chunk in chunks {
            core.feed(chunk);
            core.refresh(&mut screen);
        }
        screen
    }

    fn assert_same_screen(chunks: &[&[u8]]) {
        let ghostty = screen_after(CoreKind::Ghostty, chunks);
        let alacritty = screen_after(CoreKind::Alacritty, chunks);
        assert_eq!(ghostty.text(), alacritty.text());
        assert_eq!(ghostty.cursor, alacritty.cursor);
    }

    #[test]
    fn both_cores_show_the_same_ascii_logs() {
        for log_kind in [LogKind::Plain, LogKind::Colored] {
            let log = log_kind.lines(500);
            let chunks: Vec<&[u8]> = log.chunks(1000).collect();
            assert_same_screen(&chunks);
        }
    }

    #[test]
    fn both_cores_redraw_only_the_changed_rows() {
        assert_same_screen(&[
            b"one\r\ntwo\r\nthree",
            b"\x1b[1;1HONE",
            b"\x1b[2;1H\x1b[2K",
            b"\x1b[?1049h\x1b[5;5Hfull screen",
        ]);
    }

    #[test]
    fn ghostty_joins_an_emoji_sequence_and_alacritty_does_not() {
        let woman_coder = "👩\u{200d}💻";
        let input: &[&[u8]] = &[woman_coder.as_bytes()];
        let column = |kind| screen_after(kind, input).cursor.map(|cursor| cursor.column);
        assert_eq!(column(CoreKind::Ghostty), Some(2));
        assert_eq!(column(CoreKind::Alacritty), Some(4));
    }
}
