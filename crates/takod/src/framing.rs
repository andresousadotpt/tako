use tako_protocol::frame::{self, Frame, FrameError};
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncReadExt};

pub async fn read_frame<R: AsyncBufRead + Unpin>(
    reader: &mut R,
    max_bytes: usize,
) -> Result<Frame, FrameError> {
    let mut bytes = Vec::new();
    (&mut *reader)
        .take(frame::read_limit(max_bytes))
        .read_until(b'\n', &mut bytes)
        .await
        .map_err(FrameError::Io)?;
    frame::finish_frame(bytes, max_bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run<T>(future: impl Future<Output = T>) -> T {
        tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap()
            .block_on(future)
    }

    #[test]
    fn reads_two_lines_then_closed() {
        run(async {
            let mut reader: &[u8] = b"{}\n[]\n";
            assert_eq!(
                read_frame(&mut reader, 8).await.unwrap(),
                Frame::Line(b"{}".to_vec())
            );
            assert_eq!(
                read_frame(&mut reader, 8).await.unwrap(),
                Frame::Line(b"[]".to_vec())
            );
            assert_eq!(read_frame(&mut reader, 8).await.unwrap(), Frame::Closed);
        });
    }

    #[test]
    fn refuses_a_line_over_the_limit() {
        run(async {
            let mut reader: &[u8] = b"123456789\n";
            assert!(matches!(
                read_frame(&mut reader, 8).await,
                Err(FrameError::TooLong)
            ));
        });
    }
}
