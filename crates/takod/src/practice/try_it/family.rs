use std::collections::BTreeMap;
use std::time::Duration;

use tako_platform::running::{Running, every_process, look_up};
use tokio::time::{sleep, timeout};

const GAP: Duration = Duration::from_secs(2);
const POLL: Duration = Duration::from_millis(20);
const SIGNALS: [libc::c_int; 2] = [libc::SIGTERM, libc::SIGKILL];

#[derive(Debug, Default)]
pub struct Family(BTreeMap<u32, u64>);

impl Family {
    pub fn of(leader: u32) -> Family {
        let started = look_up(leader).ok().flatten();
        Family(
            started
                .map(|own| (leader, own.started_micros))
                .into_iter()
                .collect(),
        )
    }

    pub fn started(&self, process: u32) -> Option<u64> {
        self.0.get(&process).copied()
    }

    pub fn look(&mut self) {
        self.add_children(&every_process());
    }

    fn add_children(&mut self, running: &[(u32, Running)]) {
        loop {
            let known = self.0.len();
            for (process, own) in running {
                let parent = self.0.get(&own.parent);
                if parent.is_some_and(|started| *started <= own.started_micros) {
                    self.0.insert(*process, own.started_micros);
                }
            }
            if self.0.len() == known {
                return;
            }
        }
    }

    pub async fn end(&self) -> bool {
        for signal in SIGNALS {
            for process in self.still_running() {
                if let Ok(process) = libc::pid_t::try_from(process) {
                    unsafe { libc::kill(process, signal) };
                }
            }
            if timeout(GAP, self.gone()).await.is_ok() {
                return true;
            }
        }
        false
    }

    async fn gone(&self) {
        while self.still_running().next().is_some() {
            sleep(POLL).await;
        }
    }

    fn still_running(&self) -> impl Iterator<Item = u32> {
        let is_the_same = |(process, started): &(&u32, &u64)| {
            let now = look_up(**process).ok().flatten();
            now.is_some_and(|now| now.started_micros == **started)
        };
        self.0
            .iter()
            .filter(is_the_same)
            .map(|(process, _)| *process)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn running(process: u32, parent: u32, started_micros: u64) -> (u32, Running) {
        let own = Running {
            started_micros,
            parent,
        };
        (process, own)
    }

    #[test]
    fn a_child_stays_in_the_family_when_its_parent_is_gone() {
        let mut family = Family(BTreeMap::from([(10, 100)]));
        family.add_children(&[
            running(12, 11, 102),
            running(11, 10, 101),
            running(5, 1, 50),
        ]);
        family.add_children(&[running(12, 1, 102), running(13, 12, 103)]);
        let all: Vec<u32> = family.0.keys().copied().collect();
        assert_eq!(all, [10, 11, 12, 13]);
    }

    #[test]
    fn an_older_process_is_never_a_child() {
        let mut family = Family(BTreeMap::from([(10, 100)]));
        family.add_children(&[running(11, 10, 99)]);
        assert_eq!(family.0.len(), 1);
    }
}
