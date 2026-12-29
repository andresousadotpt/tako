use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use tokio::time::{sleep, timeout};

use super::process::STOP_GAP;

const CHECK_GAP: Duration = Duration::from_millis(20);
const LEFTOVER_SIGNALS: [libc::c_int; 2] = [libc::SIGTERM, libc::SIGKILL];
const ONLY_CHECK: libc::c_int = 0;

#[derive(Debug, Clone)]
pub struct Group(Arc<Mutex<Option<libc::pid_t>>>);

pub struct HeldGroup(Group);

impl Group {
    pub fn led_by(leader: libc::pid_t) -> Group {
        Group(Arc::new(Mutex::new(Some(leader))))
    }

    pub fn hold(&self) -> HeldGroup {
        HeldGroup(self.clone())
    }

    pub fn signal(&self, signal: libc::c_int) -> bool {
        match *self.id() {
            Some(group) => unsafe { libc::killpg(group, signal) == 0 },
            None => false,
        }
    }

    pub fn has_processes(&self) -> bool {
        self.signal(ONLY_CHECK)
    }

    pub async fn end_leftovers(&self) {
        for signal in LEFTOVER_SIGNALS {
            self.signal(signal);
            if timeout(STOP_GAP, self.emptied()).await.is_ok() {
                return;
            }
        }
    }

    async fn emptied(&self) {
        while self.has_processes() {
            sleep(CHECK_GAP).await;
        }
    }

    fn id(&self) -> MutexGuard<'_, Option<libc::pid_t>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Drop for HeldGroup {
    fn drop(&mut self) {
        self.0.id().take();
    }
}

#[cfg(test)]
impl Group {
    pub fn is_held(&self) -> bool {
        self.id().is_some()
    }

    pub fn is_led_by_another_than(&self, group: libc::pid_t) -> bool {
        self.id()
            .is_some_and(|leader| leader != group && unsafe { libc::getpgid(leader) } == leader)
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::process::CommandExt;
    use std::process::{Child, Command};

    use super::*;

    fn sleeper() -> (Child, Group) {
        let child = Command::new("/bin/sleep")
            .arg("30")
            .process_group(0)
            .spawn()
            .unwrap();
        let group = Group::led_by(libc::pid_t::try_from(child.id()).unwrap());
        (child, group)
    }

    #[test]
    fn a_group_that_isnt_held_any_more_gets_no_signal() {
        let (mut child, group) = sleeper();
        drop(group.hold());
        assert!(!group.signal(libc::SIGKILL));
        assert!(child.try_wait().unwrap().is_none());
        child.kill().unwrap();
        child.wait().unwrap();
    }

    #[tokio::test]
    async fn a_group_with_only_its_dead_leader_counts_as_empty() {
        let (mut child, group) = sleeper();
        assert!(group.signal(ONLY_CHECK));
        assert!(group.signal(libc::SIGKILL));
        timeout(STOP_GAP, group.emptied()).await.unwrap();
        child.wait().unwrap();
    }
}
