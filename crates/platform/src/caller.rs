use std::io;
use std::os::fd::BorrowedFd;
use std::path::PathBuf;

#[cfg(target_os = "macos")]
#[path = "caller/macos.rs"]
mod system;
#[cfg(not(target_os = "macos"))]
#[path = "caller/other.rs"]
mod system;

const PROCESS_ID_WORD: usize = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AuditToken([u32; 8]);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SocketEnd(u64);

impl AuditToken {
    pub fn of_last_caller(socket: BorrowedFd<'_>) -> io::Result<AuditToken> {
        let token = AuditToken(system::read_token(socket)?);
        if token.process_id() == 0 {
            return Err(io::Error::from(io::ErrorKind::NotConnected));
        }
        Ok(token)
    }

    pub fn process_id(&self) -> u32 {
        self.0[PROCESS_ID_WORD]
    }

    pub fn program(&self) -> io::Result<PathBuf> {
        system::program(&self.0)
    }

    pub fn meets(&self, requirement: &str) -> io::Result<()> {
        system::meets(&self.0, requirement)
    }

    pub fn runs_only_signed_code(&self) -> io::Result<bool> {
        system::runs_only_signed_code(&self.0)
    }

    pub fn has_as_standard_stream(&self, end: SocketEnd) -> io::Result<bool> {
        system::has_as_standard_stream(self.process_id(), end)
    }

    pub fn is_only_holder_of(&self, end: SocketEnd) -> io::Result<bool> {
        system::is_only_holder(self.process_id(), end)
    }
}

impl SocketEnd {
    pub fn of_caller(socket: BorrowedFd<'_>) -> io::Result<SocketEnd> {
        system::other_end(socket).map(SocketEnd)
    }
}

pub fn is_only_holder(socket: BorrowedFd<'_>) -> io::Result<bool> {
    system::is_own_only_holder(socket)
}

pub fn waiting_bytes(socket: BorrowedFd<'_>) -> io::Result<usize> {
    system::waiting_bytes(socket)
}
