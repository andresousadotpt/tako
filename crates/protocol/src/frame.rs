use std::fmt;
use std::io::{self, BufRead, Read};

use serde::Serialize;

pub const MAX_LINE_BYTES: usize = 8 * 1024 * 1024;

#[derive(Debug, PartialEq, Eq)]
pub enum Frame {
    Line(Vec<u8>),
    Closed,
}

#[derive(Debug)]
pub enum FrameError {
    TooLong,
    Io(io::Error),
}

impl fmt::Display for FrameError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FrameError::TooLong => write!(formatter, "a line is over {MAX_LINE_BYTES} bytes"),
            FrameError::Io(error) => write!(formatter, "{error}"),
        }
    }
}

impl std::error::Error for FrameError {}

pub fn read_limit(max_bytes: usize) -> u64 {
    max_bytes as u64 + 1
}

pub fn finish_frame(mut bytes: Vec<u8>, max_bytes: usize) -> Result<Frame, FrameError> {
    if bytes.last() == Some(&b'\n') {
        bytes.pop();
        Ok(Frame::Line(bytes))
    } else if bytes.len() > max_bytes {
        Err(FrameError::TooLong)
    } else {
        Ok(Frame::Closed)
    }
}

pub fn read_frame(reader: &mut impl BufRead, max_bytes: usize) -> Result<Frame, FrameError> {
    let mut bytes = Vec::new();
    reader
        .by_ref()
        .take(read_limit(max_bytes))
        .read_until(b'\n', &mut bytes)
        .map_err(FrameError::Io)?;
    finish_frame(bytes, max_bytes)
}

pub fn encode_line(message: &impl Serialize) -> serde_json::Result<Vec<u8>> {
    let mut line = serde_json::to_vec(message)?;
    line.push(b'\n');
    Ok(line)
}

#[cfg(test)]
mod tests {
    use std::io::{BufReader, Cursor};

    use super::*;

    struct Chunks {
        chunks: Vec<Vec<u8>>,
    }

    impl Read for Chunks {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            if self.chunks.is_empty() {
                return Ok(0);
            }
            let chunk = self.chunks.remove(0);
            buffer[..chunk.len()].copy_from_slice(&chunk);
            Ok(chunk.len())
        }
    }

    fn line(text: &str) -> Frame {
        Frame::Line(text.as_bytes().to_vec())
    }

    #[test]
    fn joins_a_line_split_over_two_reads() {
        let chunks = Chunks {
            chunks: vec![b"{\"a\":".to_vec(), b"1}\n".to_vec()],
        };
        let mut reader = BufReader::new(chunks);
        assert_eq!(read_frame(&mut reader, 64).unwrap(), line("{\"a\":1}"));
        assert_eq!(read_frame(&mut reader, 64).unwrap(), Frame::Closed);
    }

    #[test]
    fn splits_two_messages_from_one_read() {
        let chunks = Chunks {
            chunks: vec![b"{\"a\":1}\n{\"b\":2}\n".to_vec()],
        };
        let mut reader = BufReader::new(chunks);
        assert_eq!(read_frame(&mut reader, 64).unwrap(), line("{\"a\":1}"));
        assert_eq!(read_frame(&mut reader, 64).unwrap(), line("{\"b\":2}"));
    }

    #[test]
    fn takes_a_line_at_the_limit() {
        let mut reader = Cursor::new(b"12345678\n".to_vec());
        assert_eq!(read_frame(&mut reader, 8).unwrap(), line("12345678"));
    }

    #[test]
    fn refuses_a_line_over_the_limit() {
        let mut reader = Cursor::new(b"123456789\n".to_vec());
        assert!(matches!(
            read_frame(&mut reader, 8),
            Err(FrameError::TooLong)
        ));
    }

    #[test]
    fn drops_a_last_line_with_no_newline() {
        let mut reader = Cursor::new(b"{\"a\":1}".to_vec());
        assert_eq!(read_frame(&mut reader, 64).unwrap(), Frame::Closed);
    }

    #[test]
    fn encodes_one_compact_line() {
        let encoded = encode_line(&serde_json::json!({"text": "a\nb"})).unwrap();
        assert_eq!(encoded, b"{\"text\":\"a\\nb\"}\n");
    }
}
