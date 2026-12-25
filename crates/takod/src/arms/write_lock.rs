use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use tako_protocol::arm::ArmId;
use tokio::sync::watch;

#[derive(Debug, Clone, Default)]
pub struct WriteLocks {
    line: Arc<Line>,
}

#[derive(Debug, Default)]
struct Line {
    places: Mutex<Places>,
    moved: watch::Sender<()>,
}

#[derive(Debug, Default)]
struct Places {
    last_ticket: u64,
    in_order: Vec<InLine>,
}

#[derive(Debug)]
struct InLine {
    ticket: u64,
    folder: PathBuf,
    arm: ArmId,
}

#[derive(Debug)]
pub struct WriteLock {
    line: Arc<Line>,
    ticket: u64,
}

impl WriteLocks {
    pub async fn take(
        &self,
        folder: &Path,
        arm: &ArmId,
        waits_for: impl Fn(Option<ArmId>),
    ) -> WriteLock {
        let mut moved = self.line.moved.subscribe();
        let lock = self.get_in_line(folder, arm);
        let mut told = None;
        loop {
            let ahead = lock.first_ahead();
            if ahead != told {
                waits_for(ahead.clone());
                told.clone_from(&ahead);
            }
            if ahead.is_none() || moved.changed().await.is_err() {
                return lock;
            }
        }
    }

    fn get_in_line(&self, folder: &Path, arm: &ArmId) -> WriteLock {
        let mut places = self.line.places();
        places.last_ticket += 1;
        let ticket = places.last_ticket;
        places.in_order.push(InLine {
            ticket,
            folder: folder.to_path_buf(),
            arm: arm.clone(),
        });
        WriteLock {
            line: Arc::clone(&self.line),
            ticket,
        }
    }
}

impl WriteLock {
    fn first_ahead(&self) -> Option<ArmId> {
        let places = self.line.places();
        let mine = places
            .in_order
            .iter()
            .position(|one| one.ticket == self.ticket)?;
        let (ahead, from_mine) = places.in_order.split_at(mine);
        let folder = &from_mine.first()?.folder;
        ahead
            .iter()
            .find(|one| share_files(&one.folder, folder))
            .map(|one| one.arm.clone())
    }
}

impl Drop for WriteLock {
    fn drop(&mut self) {
        self.line
            .places()
            .in_order
            .retain(|one| one.ticket != self.ticket);
        self.line.moved.send_replace(());
    }
}

impl Line {
    fn places(&self) -> MutexGuard<'_, Places> {
        self.places.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn share_files(one: &Path, other: &Path) -> bool {
    one.starts_with(other) || other.starts_with(one)
}

#[cfg(test)]
mod tests {
    use std::future::Future;
    use std::pin::pin;
    use std::task::{Context, Poll, Waker};

    use super::*;

    fn arm(name: &str) -> ArmId {
        ArmId(name.to_string())
    }

    fn poll<T>(future: impl Future<Output = T>) -> Poll<T> {
        pin!(future).poll(&mut Context::from_waker(Waker::noop()))
    }

    fn try_to_take(locks: &WriteLocks, folder: &str, name: &str) -> Result<WriteLock, ArmId> {
        let ahead = Mutex::new(None);
        let told = |arm| *ahead.lock().unwrap() = arm;
        match poll(locks.take(Path::new(folder), &arm(name), told)) {
            Poll::Ready(lock) => Ok(lock),
            Poll::Pending => Err(ahead.into_inner().unwrap().unwrap()),
        }
    }

    #[test]
    fn one_arm_writes_in_a_folder_and_in_the_folders_inside_it() {
        for (first, second) in [
            ("/course", "/course"),
            ("/course", "/course/week-1"),
            ("/course/week-1", "/course"),
        ] {
            let locks = WriteLocks::default();
            let held = try_to_take(&locks, first, "writer-1").unwrap();
            let waits_for = try_to_take(&locks, second, "writer-2").unwrap_err();
            assert_eq!(waits_for, arm("writer-1"), "{first} and {second}");
            drop(held);
            assert!(try_to_take(&locks, second, "writer-2").is_ok());
        }
    }

    #[test]
    fn folders_next_to_each_other_dont_wait() {
        let locks = WriteLocks::default();
        let _one = try_to_take(&locks, "/course/week-1", "writer-1").unwrap();
        assert!(try_to_take(&locks, "/course/week-10", "writer-2").is_ok());
        assert!(try_to_take(&locks, "/notes", "writer-3").is_ok());
    }

    #[test]
    fn an_arm_that_stops_waiting_leaves_the_line() {
        let locks = WriteLocks::default();
        let held = try_to_take(&locks, "/course", "writer-1").unwrap();
        assert!(try_to_take(&locks, "/course", "writer-2").is_err());
        drop(held);
        assert!(try_to_take(&locks, "/course", "writer-3").is_ok());
    }

    #[tokio::test]
    async fn arms_write_in_the_order_they_came_and_hear_who_is_ahead() {
        let locks = WriteLocks::default();
        let first = locks
            .take(Path::new("/course"), &arm("writer-1"), |_| ())
            .await;
        let (heard, mut hears) = tokio::sync::mpsc::unbounded_channel();
        let mut waiting = Vec::new();
        for name in ["writer-2", "writer-3"] {
            let (locks, told) = (locks.clone(), heard.clone());
            waiting.push(tokio::spawn(async move {
                let tell = |ahead: Option<ArmId>| told.send((name, ahead)).unwrap();
                locks.take(Path::new("/course"), &arm(name), tell).await
            }));
            assert_eq!(hears.recv().await, Some((name, Some(arm("writer-1")))));
        }
        drop(first);
        let mut now = [hears.recv().await.unwrap(), hears.recv().await.unwrap()];
        now.sort_by_key(|(name, _)| *name);
        assert_eq!(now[0], ("writer-2", None));
        assert_eq!(now[1], ("writer-3", Some(arm("writer-2"))));
        drop(waiting.remove(0).await.unwrap());
        assert_eq!(hears.recv().await, Some(("writer-3", None)));
    }
}
