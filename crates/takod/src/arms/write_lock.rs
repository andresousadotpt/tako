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
    folders: Vec<PathBuf>,
    writer: Writer,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Writer {
    Arm(ArmId),
    Undo,
    NewRepo,
    SaveAsAFolder,
}

#[derive(Debug)]
pub struct WriteLock {
    line: Arc<Line>,
    ticket: u64,
}

impl WriteLocks {
    pub async fn take(
        &self,
        folders: Vec<PathBuf>,
        arm: &ArmId,
        waits_for: impl Fn(Option<ArmId>),
    ) -> WriteLock {
        let mut moved = self.line.moved.subscribe();
        let lock = self.get_in_line(folders, Writer::Arm(arm.clone()));
        let mut told = None;
        loop {
            let ahead = lock.first_ahead();
            if ahead != told {
                waits_for(ahead.clone().and_then(Writer::arm));
                told.clone_from(&ahead);
            }
            if ahead.is_none() || moved.changed().await.is_err() {
                return lock;
            }
        }
    }

    pub fn take_now(&self, folders: Vec<PathBuf>, writer: Writer) -> Result<WriteLock, Writer> {
        let lock = self.get_in_line(folders, writer);
        match lock.first_ahead() {
            Some(ahead) => Err(ahead),
            None => Ok(lock),
        }
    }

    pub fn get_in_line(&self, folders: Vec<PathBuf>, writer: Writer) -> WriteLock {
        let mut places = self.line.places();
        places.last_ticket += 1;
        let ticket = places.last_ticket;
        places.in_order.push(InLine {
            ticket,
            folders,
            writer,
        });
        WriteLock {
            line: Arc::clone(&self.line),
            ticket,
        }
    }
}

impl Writer {
    fn arm(self) -> Option<ArmId> {
        match self {
            Writer::Arm(arm) => Some(arm),
            Writer::Undo | Writer::NewRepo | Writer::SaveAsAFolder => None,
        }
    }
}

impl WriteLock {
    fn first_ahead(&self) -> Option<Writer> {
        let places = self.line.places();
        let mine = places
            .in_order
            .iter()
            .position(|one| one.ticket == self.ticket)?;
        let (ahead, from_mine) = places.in_order.split_at(mine);
        let mine = from_mine.first()?;
        ahead
            .iter()
            .find(|one| one.shares_files_with(mine))
            .map(|one| one.writer.clone())
    }
}

impl InLine {
    fn shares_files_with(&self, other: &InLine) -> bool {
        self.folders
            .iter()
            .any(|one| other.folders.iter().any(|other| share_files(one, other)))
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

pub fn share_files(one: &Path, other: &Path) -> bool {
    one.starts_with(other) || other.starts_with(one)
}

#[cfg(test)]
mod tests {
    use std::future::Future;
    use std::pin::pin;
    use std::task::{Context, Poll, Waker};
    use std::time::Duration;

    use super::*;

    fn arm(name: &str) -> ArmId {
        ArmId(name.to_string())
    }

    fn poll<T>(future: impl Future<Output = T>) -> Poll<T> {
        pin!(future).poll(&mut Context::from_waker(Waker::noop()))
    }

    fn folders(paths: &[&str]) -> Vec<PathBuf> {
        paths.iter().map(PathBuf::from).collect()
    }

    fn try_to_take(locks: &WriteLocks, paths: &[&str], name: &str) -> Result<WriteLock, ArmId> {
        let ahead = Mutex::new(None);
        let told = |arm| *ahead.lock().unwrap() = arm;
        match poll(locks.take(folders(paths), &arm(name), told)) {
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
            let held = try_to_take(&locks, &[first], "writer-1").unwrap();
            let waits_for = try_to_take(&locks, &[second], "writer-2").unwrap_err();
            assert_eq!(waits_for, arm("writer-1"), "{first} and {second}");
            drop(held);
            assert!(try_to_take(&locks, &[second], "writer-2").is_ok());
        }
    }

    #[test]
    fn an_undo_never_waits_in_line() {
        let locks = WriteLocks::default();
        let held = try_to_take(&locks, &["/course/week-1"], "writer-1").unwrap();
        let ahead = locks
            .take_now(folders(&["/course"]), Writer::Undo)
            .unwrap_err();
        assert_eq!(ahead, Writer::Arm(arm("writer-1")));
        drop(held);
        assert!(try_to_take(&locks, &["/course"], "writer-2").is_ok());
        assert!(locks.take_now(folders(&["/course"]), Writer::Undo).is_ok());
    }

    #[tokio::test]
    async fn an_undo_lets_no_arm_that_already_waits_wait_longer() {
        let locks = WriteLocks::default();
        let held = try_to_take(&locks, &["/course"], "writer-1").unwrap();
        let second = arm("writer-2");
        let mut waits = pin!(locks.take(folders(&["/course"]), &second, |_| ()));
        assert!(poll(waits.as_mut()).is_pending());
        drop(held);
        let ahead = locks
            .take_now(folders(&["/course"]), Writer::Undo)
            .unwrap_err();
        assert_eq!(ahead, Writer::Arm(second.clone()));
        drop(waits.await);
    }

    #[tokio::test]
    async fn an_arm_waits_for_an_undo() {
        let locks = WriteLocks::default();
        let undo = locks.take_now(folders(&["/course"]), Writer::Undo).unwrap();
        assert_eq!(
            locks
                .take_now(folders(&["/course"]), Writer::Undo)
                .unwrap_err(),
            Writer::Undo
        );
        let first = arm("writer-1");
        let mut waits = pin!(locks.take(folders(&["/course"]), &first, |_| ()));
        assert!(poll(waits.as_mut()).is_pending());
        drop(undo);
        drop(waits.await);
    }

    #[test]
    fn folders_next_to_each_other_dont_wait() {
        let locks = WriteLocks::default();
        let _one = try_to_take(&locks, &["/course/week-1"], "writer-1").unwrap();
        assert!(try_to_take(&locks, &["/course/week-10"], "writer-2").is_ok());
        assert!(try_to_take(&locks, &["/notes"], "writer-3").is_ok());
    }

    #[test]
    fn an_arm_that_stops_waiting_leaves_the_line() {
        let locks = WriteLocks::default();
        let held = try_to_take(&locks, &["/course"], "writer-1").unwrap();
        assert!(try_to_take(&locks, &["/course"], "writer-2").is_err());
        drop(held);
        assert!(try_to_take(&locks, &["/course"], "writer-3").is_ok());
    }

    #[tokio::test]
    async fn arms_write_in_the_order_they_came_and_hear_who_is_ahead() {
        let locks = WriteLocks::default();
        let first = locks
            .take(folders(&["/course"]), &arm("writer-1"), |_| ())
            .await;
        let (heard, mut hears) = tokio::sync::mpsc::unbounded_channel();
        let mut waiting = Vec::new();
        for name in ["writer-2", "writer-3"] {
            let (locks, told) = (locks.clone(), heard.clone());
            waiting.push(tokio::spawn(async move {
                let tell = |ahead: Option<ArmId>| told.send((name, ahead)).unwrap();
                locks.take(folders(&["/course"]), &arm(name), tell).await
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

    #[test]
    fn an_arm_with_several_folders_waits_for_each_of_them() {
        let locks = WriteLocks::default();
        let course = try_to_take(&locks, &["/course"], "writer-1").unwrap();
        let notes = try_to_take(&locks, &["/notes"], "writer-2").unwrap();
        let both = ["/worktree", "/notes/week-1", "/course"];
        let waits_for = |locks| try_to_take(locks, &both, "writer-3").unwrap_err();
        assert_eq!(waits_for(&locks), arm("writer-1"));
        drop(course);
        assert_eq!(waits_for(&locks), arm("writer-2"));
        drop(notes);
        let _both = try_to_take(&locks, &both, "writer-3").unwrap();
        for folder in both {
            let waits_for = try_to_take(&locks, &[folder], "writer-4").unwrap_err();
            assert_eq!(waits_for, arm("writer-3"));
        }
        assert!(try_to_take(&locks, &["/other"], "writer-4").is_ok());
    }

    #[tokio::test]
    async fn a_waiting_arm_keeps_its_place_in_line_for_all_its_folders() {
        let locks = WriteLocks::default();
        let course = try_to_take(&locks, &["/course"], "writer-1").unwrap();
        let second = arm("writer-2");
        let mut both = pin!(locks.take(folders(&["/course", "/notes"]), &second, |_| ()));
        assert!(poll(both.as_mut()).is_pending());
        let waits_for = try_to_take(&locks, &["/notes"], "writer-3").unwrap_err();
        assert_eq!(waits_for, second);
        drop(course);
        drop(both.await);
        assert!(try_to_take(&locks, &["/notes"], "writer-3").is_ok());
    }

    #[tokio::test]
    async fn arms_that_want_the_same_folders_in_another_order_never_wait_for_each_other() {
        let locks = WriteLocks::default();
        let mut turns = Vec::new();
        for (name, paths) in [
            ("writer-1", ["/course", "/notes"]),
            ("writer-2", ["/notes", "/course"]),
        ] {
            let locks = locks.clone();
            turns.push(tokio::spawn(async move {
                for _ in 0..100 {
                    let lock = locks.take(folders(&paths), &arm(name), |_| ()).await;
                    tokio::task::yield_now().await;
                    drop(lock);
                }
            }));
        }
        for turn in turns {
            let ended = tokio::time::timeout(Duration::from_secs(10), turn).await;
            ended.expect("the arms wait for each other").unwrap();
        }
    }
}
