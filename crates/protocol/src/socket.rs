use std::io::{self, Read, Write};
use std::ops::Deref;
use std::os::fd::{AsFd, BorrowedFd};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::sync::Arc;

#[derive(Debug, Clone)]
pub struct SharedSocket(Arc<UnixStream>);

impl SharedSocket {
    pub fn connect(path: &Path) -> io::Result<SharedSocket> {
        UnixStream::connect(path).map(SharedSocket::from)
    }
}

impl From<UnixStream> for SharedSocket {
    fn from(socket: UnixStream) -> SharedSocket {
        SharedSocket(Arc::new(socket))
    }
}

impl Deref for SharedSocket {
    type Target = UnixStream;

    fn deref(&self) -> &UnixStream {
        &self.0
    }
}

impl AsFd for SharedSocket {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.0.as_fd()
    }
}

impl Read for SharedSocket {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        (&*self.0).read(buffer)
    }
}

impl Write for SharedSocket {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        (&*self.0).write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        (&*self.0).flush()
    }
}

#[cfg(test)]
mod tests {
    use std::os::fd::AsRawFd;

    use super::*;

    #[test]
    fn a_clone_reads_and_writes_through_the_same_open_file() {
        let (ours, theirs) = UnixStream::pair().unwrap();
        let (mut ours, mut theirs) = (SharedSocket::from(ours), SharedSocket::from(theirs));
        let mut clone = ours.clone();
        assert_eq!(clone.as_raw_fd(), ours.as_raw_fd());
        clone.write_all(b"a").unwrap();
        ours.write_all(b"b").unwrap();
        let mut read = [0; 2];
        theirs.read_exact(&mut read).unwrap();
        assert_eq!(&read, b"ab");
    }
}
