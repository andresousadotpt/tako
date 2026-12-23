use std::io;
use std::os::fd::BorrowedFd;
use std::path::PathBuf;

use super::SocketEnd;

pub fn read_token(_: BorrowedFd<'_>) -> io::Result<[u32; 8]> {
    Err(unsupported())
}

pub fn program(_: &[u32; 8]) -> io::Result<PathBuf> {
    Err(unsupported())
}

pub fn meets(_: &[u32; 8], _: &str) -> io::Result<()> {
    Err(unsupported())
}

pub fn runs_only_signed_code(_: &[u32; 8]) -> io::Result<bool> {
    Err(unsupported())
}

pub fn has_as_standard_stream(_: u32, _: SocketEnd) -> io::Result<bool> {
    Err(unsupported())
}

pub fn is_only_holder(_: u32, _: SocketEnd) -> io::Result<bool> {
    Err(unsupported())
}

pub fn is_own_only_holder(_: BorrowedFd<'_>) -> io::Result<bool> {
    Ok(true)
}

pub fn other_end(_: BorrowedFd<'_>) -> io::Result<u64> {
    Err(unsupported())
}

pub fn waiting_bytes(_: BorrowedFd<'_>) -> io::Result<usize> {
    Err(unsupported())
}

fn unsupported() -> io::Error {
    io::Error::from(io::ErrorKind::Unsupported)
}
