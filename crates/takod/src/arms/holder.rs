use std::io;

use serde::{Deserialize, Serialize};
use tako_platform::running::Running;

pub type LookUp = fn(u32) -> io::Result<Option<Running>>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProcessMark {
    pub process: u32,
    pub started: u64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Holder {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tako: Option<ProcessMark>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cli: Option<ProcessMark>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub terminal_cli: Option<ProcessMark>,
}

impl ProcessMark {
    pub fn new(process: u32, running: Running) -> ProcessMark {
        ProcessMark {
            process,
            started: running.started_micros,
        }
    }

    pub fn of(process: u32, look_up: LookUp) -> Option<ProcessMark> {
        let running = look_up(process).ok()??;
        Some(ProcessMark::new(process, running))
    }

    pub fn surely_runs(&self, look_up: LookUp) -> bool {
        ProcessMark::of(self.process, look_up) == Some(*self)
    }

    pub fn has_ended(&self, look_up: LookUp) -> bool {
        match look_up(self.process) {
            Ok(Some(running)) => running.started_micros != self.started,
            Ok(None) => true,
            Err(error) => {
                tracing::debug!(%error, process = self.process, "can't read a process");
                false
            }
        }
    }
}

impl Holder {
    pub fn tako(tako: ProcessMark) -> Holder {
        Holder {
            tako: Some(tako),
            ..Holder::default()
        }
    }

    pub fn terminal_cli(cli: ProcessMark) -> Holder {
        Holder {
            terminal_cli: Some(cli),
            ..Holder::default()
        }
    }

    pub fn lost_cli(&self, look_up: LookUp) -> Option<ProcessMark> {
        self.terminal_cli.filter(|cli| cli.surely_runs(look_up))
    }

    pub fn process(&self) -> Option<u32> {
        self.last().map(|mark| mark.process)
    }

    pub fn has_ended(&self, look_up: LookUp) -> bool {
        self.last().is_none_or(|mark| mark.has_ended(look_up))
    }

    fn last(&self) -> Option<ProcessMark> {
        self.terminal_cli.or(self.cli).or(self.tako)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TAKO: ProcessMark = ProcessMark {
        process: 10,
        started: 100,
    };
    const CLI: ProcessMark = ProcessMark {
        process: 11,
        started: 110,
    };

    fn running(started_micros: u64) -> io::Result<Option<Running>> {
        Ok(Some(Running {
            started_micros,
            parent: 1,
        }))
    }

    fn both_run(process: u32) -> io::Result<Option<Running>> {
        running(u64::from(process) * 10)
    }

    fn only_tako_runs(process: u32) -> io::Result<Option<Running>> {
        if process == TAKO.process {
            running(TAKO.started)
        } else {
            Ok(None)
        }
    }

    fn both_ids_belong_to_new_processes(_: u32) -> io::Result<Option<Running>> {
        running(999)
    }

    fn cant_be_read(_: u32) -> io::Result<Option<Running>> {
        Err(io::Error::from(io::ErrorKind::PermissionDenied))
    }

    fn both() -> Holder {
        Holder {
            tako: Some(TAKO),
            cli: Some(CLI),
            ..Holder::default()
        }
    }

    #[test]
    fn tako_holds_the_arm_until_its_cli_is_known() {
        assert_eq!(Holder::tako(TAKO).process(), Some(TAKO.process));
        assert!(!Holder::tako(TAKO).has_ended(only_tako_runs));
        assert_eq!(both().process(), Some(CLI.process));
        assert!(!both().has_ended(both_run));
        assert!(both().has_ended(only_tako_runs));
    }

    #[test]
    fn a_process_id_that_was_used_again_holds_nothing() {
        assert!(Holder::tako(TAKO).has_ended(both_ids_belong_to_new_processes));
        assert!(both().has_ended(both_ids_belong_to_new_processes));
    }

    #[test]
    fn a_process_that_cant_be_read_still_holds_the_arm() {
        assert!(!both().has_ended(cant_be_read));
    }

    #[test]
    fn only_a_cli_in_a_tako_terminal_can_be_lost() {
        let holder = Holder::terminal_cli(CLI);
        assert_eq!(holder.process(), Some(CLI.process));
        assert_eq!(holder.lost_cli(both_run), Some(CLI));
        assert!(!holder.has_ended(both_run));
        assert_eq!(both().lost_cli(both_run), None);
        assert_eq!(Holder::tako(TAKO).lost_cli(both_run), None);
    }

    #[test]
    fn a_cli_is_lost_only_when_its_process_is_surely_the_same() {
        let holder = Holder::terminal_cli(CLI);
        let look_ups: [LookUp; 3] = [
            only_tako_runs,
            both_ids_belong_to_new_processes,
            cant_be_read,
        ];
        for look_up in look_ups {
            assert_eq!(holder.lost_cli(look_up), None);
        }
        assert!(!holder.has_ended(cant_be_read));
    }

    #[test]
    fn a_holder_with_no_process_has_ended() {
        assert!(Holder::default().has_ended(both_run));
    }
}
