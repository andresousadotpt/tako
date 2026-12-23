use std::io;
use std::os::fd::{AsFd, BorrowedFd};
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use tako_protocol::Client;

use crate::caller;

pub const LIMIT: Duration = Duration::from_secs(1);
pub const PAUSE: Duration = Duration::from_millis(2);
const CONNECTIONS: u32 = 3;

pub fn connect(socket: &Path) -> io::Result<Client> {
    first_held_once(|| Client::connect(socket))
}

fn first_held_once<S: AsFd>(connect: impl Fn() -> io::Result<S>) -> io::Result<S> {
    let mut connected = connect()?;
    for _ in 1..CONNECTIONS {
        if becomes_only_holder(connected.as_fd()) {
            break;
        }
        connected = connect()?;
    }
    Ok(connected)
}

fn becomes_only_holder(socket: BorrowedFd<'_>) -> bool {
    let started = Instant::now();
    loop {
        if matches!(caller::is_only_holder(socket), Ok(true)) {
            return true;
        }
        if started.elapsed() >= LIMIT {
            return false;
        }
        thread::sleep(PAUSE);
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use std::cell::RefCell;
    use std::os::unix::net::UnixStream;

    use super::*;

    fn connections_until_held_once(shared: usize) -> usize {
        let copies = RefCell::new(Vec::new());
        let made = RefCell::new(0);
        first_held_once(|| {
            let (socket, _) = UnixStream::pair()?;
            if *made.borrow() < shared {
                copies.borrow_mut().push(socket.try_clone()?);
            }
            *made.borrow_mut() += 1;
            Ok(socket)
        })
        .unwrap();
        made.into_inner()
    }

    #[test]
    fn connects_again_until_this_program_is_the_only_holder_at_most_3_times() {
        for (shared, connections) in [(0, 1), (1, 2), (5, 3)] {
            assert_eq!(connections_until_held_once(shared), connections);
        }
    }
}
