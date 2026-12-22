use tako_protocol::RpcError;
use tako_protocol::arm::ArmId;
use tako_protocol::attach::ArmBusyData;
use tako_protocol::types::TerminalId;

use super::holder::{Holder, LookUp, ProcessMark};
use super::{Arms, Registry};
use crate::clients::ConnectionId;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Owner {
    Connection(ConnectionId),
    Terminal(TerminalId),
    Cleanup,
    Nobody,
}

impl Owner {
    fn unlocks_by_itself(&self) -> bool {
        matches!(self, Owner::Terminal(_) | Owner::Cleanup)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Lock {
    owner: Owner,
    holder: Holder,
}

impl Arms {
    pub fn lock(&self, arm: &ArmId, owner: Owner, holder: Holder) -> Result<(), RpcError> {
        let mut registry = self.registry();
        registry.refuse_attached(arm)?;
        registry
            .attached
            .insert(arm.clone(), Lock { owner, holder });
        self.attaches.notify_one();
        Ok(())
    }

    pub fn give_back(&self, arm: &ArmId, owner: &Owner) -> bool {
        let mut registry = self.registry();
        let is_owner = registry
            .attached
            .get(arm)
            .is_some_and(|lock| lock.owner == *owner);
        is_owner && registry.attached.remove(arm).is_some()
    }

    pub fn release(&self, arm: &ArmId, owner: &Owner, look_up: LookUp) -> bool {
        let mut registry = self.registry();
        let Some(lock) = registry
            .attached
            .get_mut(arm)
            .filter(|lock| lock.owner == *owner)
        else {
            return false;
        };
        if lock.holder.has_ended(look_up) {
            registry.attached.remove(arm);
            return true;
        }
        lock.owner = Owner::Nobody;
        false
    }

    pub fn cli_runs_in(&self, arm: &ArmId, terminal: &TerminalId, cli: ProcessMark) {
        let owner = Owner::Terminal(terminal.clone());
        if let Some(lock) = self.registry().attached.get_mut(arm)
            && lock.owner == owner
        {
            lock.holder = Holder::terminal_cli(cli);
        }
    }

    pub fn holder_for(&self, arm: &ArmId, connection: ConnectionId) -> Result<Holder, RpcError> {
        self.registry()
            .lock_of(arm, connection)
            .map(|lock| lock.holder)
    }

    pub fn cli_started(
        &self,
        arm: &ArmId,
        connection: ConnectionId,
        cli: ProcessMark,
    ) -> Result<(), RpcError> {
        let mut registry = self.registry();
        let lock = registry.lock_of(arm, connection)?;
        if lock.holder.cli.is_some() {
            return Err(RpcError::invalid_request(format!(
                "tako already knows the process of {arm}'s CLI."
            )));
        }
        lock.holder.cli = Some(cli);
        Ok(())
    }

    pub fn unlock(
        &self,
        arm: &ArmId,
        connection: ConnectionId,
        look_up: LookUp,
    ) -> Result<(), RpcError> {
        let mut registry = self.registry();
        let Some(lock) = registry.attached.get(arm) else {
            return Ok(());
        };
        let cli_runs = lock.holder.cli.is_some_and(|cli| !cli.has_ended(look_up));
        if lock.owner != Owner::Connection(connection) || cli_runs {
            return registry.refuse_attached(arm);
        }
        registry.attached.remove(arm);
        Ok(())
    }

    pub fn unlock_ended(&self, look_up: LookUp) -> Vec<ArmId> {
        let mut registry = self.registry();
        let ended: Vec<ArmId> = registry
            .attached
            .iter()
            .filter(|(_, lock)| !lock.owner.unlocks_by_itself() && lock.holder.has_ended(look_up))
            .map(|(arm, _)| arm.clone())
            .collect();
        for arm in &ended {
            registry.attached.remove(arm);
        }
        ended
    }

    pub async fn until_one_is_attached(&self) {
        while self.registry().attached.is_empty() {
            self.attaches.notified().await;
        }
    }

    pub fn holder_of(&self, arm: &ArmId) -> Option<Holder> {
        self.registry().attached.get(arm).map(|lock| lock.holder)
    }

    pub fn is_attached(&self, arm: &ArmId) -> bool {
        self.registry().attached.contains_key(arm)
    }

    pub fn refuse_attached(&self, arm: &ArmId) -> Result<(), RpcError> {
        self.registry().refuse_attached(arm)
    }
}

impl Registry {
    pub(super) fn refuse_attached(&self, arm: &ArmId) -> Result<(), RpcError> {
        match self.attached.get(arm) {
            Some(lock) => Err(RpcError::arm_in_cli(arm, lock.holder.process())),
            None => Ok(()),
        }
    }

    fn lock_of(&mut self, arm: &ArmId, connection: ConnectionId) -> Result<&mut Lock, RpcError> {
        self.attached
            .get_mut(arm)
            .filter(|lock| lock.owner == Owner::Connection(connection))
            .ok_or_else(|| {
                RpcError::invalid_request(format!("This connection didn't attach {arm}."))
            })
    }
}

pub fn arm_works(arm: &ArmId) -> RpcError {
    RpcError::arm_busy(ArmBusyData {
        arm: arm.clone(),
        attached: false,
    })
}

#[cfg(test)]
mod tests {
    use std::io;

    use serde_json::Value;
    use tako_platform::running::Running;
    use tako_protocol::attach::ArmInCliData;
    use tako_protocol::code;
    use tako_protocol::storage::RepoId;
    use tako_protocol::types::SessionId;

    use super::*;
    use crate::arms::queued::QueuedPrompt;

    const STARTED: u64 = 7;

    fn arm() -> ArmId {
        ArmId("fake-1".to_string())
    }

    fn mark(process: u32) -> ProcessMark {
        ProcessMark {
            process,
            started: STARTED,
        }
    }

    fn tako() -> Holder {
        Holder::tako(mark(10))
    }

    fn runs(_: u32) -> io::Result<Option<Running>> {
        Ok(Some(Running {
            started_micros: STARTED,
            parent: 1,
        }))
    }

    fn ended(_: u32) -> io::Result<Option<Running>> {
        Ok(None)
    }

    fn process_in(error: &RpcError) -> Option<u32> {
        assert_eq!(error.code, code::ARM_BUSY);
        error.data_as::<ArmInCliData>().unwrap().process
    }

    #[test]
    fn a_second_attach_is_refused_with_the_process_that_holds_the_arm() {
        let arms = Arms::default();
        arms.lock(&arm(), Owner::Connection(1), tako()).unwrap();
        let error = arms.lock(&arm(), Owner::Connection(2), tako()).unwrap_err();
        assert_eq!(process_in(&error), Some(10));
        arms.cli_started(&arm(), 1, mark(11)).unwrap();
        let error = arms.lock(&arm(), Owner::Connection(2), tako()).unwrap_err();
        assert_eq!(process_in(&error), Some(11));
    }

    #[test]
    fn only_the_connection_that_attached_unlocks() {
        let arms = Arms::default();
        arms.lock(&arm(), Owner::Connection(1), tako()).unwrap();
        assert!(arms.unlock(&arm(), 2, runs).is_err());
        arms.unlock(&arm(), 1, runs).unwrap();
        assert!(!arms.is_attached(&arm()));
    }

    #[test]
    fn an_arm_doesnt_unlock_while_its_cli_runs() {
        let arms = Arms::default();
        arms.lock(&arm(), Owner::Connection(1), tako()).unwrap();
        arms.cli_started(&arm(), 1, mark(11)).unwrap();
        assert!(arms.unlock(&arm(), 1, runs).is_err());
        assert!(arms.unlock_ended(runs).is_empty());
        assert!(arms.is_attached(&arm()));
        assert_eq!(arms.unlock_ended(ended), [arm()]);
        assert!(!arms.is_attached(&arm()));
    }

    #[test]
    fn only_the_connection_that_attached_names_the_cli_and_only_once() {
        let arms = Arms::default();
        arms.lock(&arm(), Owner::Connection(1), tako()).unwrap();
        assert!(arms.cli_started(&arm(), 2, mark(11)).is_err());
        arms.cli_started(&arm(), 1, mark(11)).unwrap();
        assert!(arms.cli_started(&arm(), 1, mark(12)).is_err());
        assert_eq!(arms.holder_of(&arm()).unwrap().cli, Some(mark(11)));
    }

    #[test]
    fn an_arm_locked_again_after_a_restart_belongs_to_no_connection() {
        let arms = Arms::default();
        arms.lock(&arm(), Owner::Nobody, tako()).unwrap();
        assert!(arms.cli_started(&arm(), 1, mark(11)).is_err());
        assert!(arms.unlock(&arm(), 1, runs).is_err());
        assert_eq!(arms.unlock_ended(ended), [arm()]);
    }

    fn terminal() -> TerminalId {
        TerminalId("7".to_string())
    }

    fn held_by_a_terminal() -> Arms {
        let arms = Arms::default();
        let owner = Owner::Terminal(terminal());
        arms.lock(&arm(), owner, Holder::default()).unwrap();
        arms
    }

    #[test]
    fn a_connection_never_unlocks_an_arm_that_a_terminal_holds() {
        let arms = held_by_a_terminal();
        assert!(arms.unlock(&arm(), 1, ended).is_err());
        assert!(arms.cli_started(&arm(), 1, mark(11)).is_err());
        assert!(arms.unlock_ended(ended).is_empty());
        assert!(!arms.release(&arm(), &Owner::Connection(1), ended));
        assert!(!arms.give_back(&arm(), &Owner::Connection(1)));
        assert!(arms.is_attached(&arm()));
    }

    #[test]
    fn only_the_terminal_that_holds_an_arm_names_its_cli_and_unlocks_it() {
        let arms = held_by_a_terminal();
        let other = TerminalId("8".to_string());
        arms.cli_runs_in(&arm(), &other, mark(12));
        assert_eq!(arms.holder_of(&arm()), Some(Holder::default()));
        arms.cli_runs_in(&arm(), &terminal(), mark(11));
        let holder = Holder::terminal_cli(mark(11));
        assert_eq!(arms.holder_of(&arm()), Some(holder));
        assert!(!arms.release(&arm(), &Owner::Terminal(other), ended));
        assert!(arms.release(&arm(), &Owner::Terminal(terminal()), ended));
        assert!(!arms.is_attached(&arm()));
    }

    #[test]
    fn a_cli_that_outlives_its_terminal_keeps_the_arm_locked_until_it_ends() {
        let arms = held_by_a_terminal();
        arms.cli_runs_in(&arm(), &terminal(), mark(11));
        assert!(!arms.release(&arm(), &Owner::Terminal(terminal()), runs));
        assert!(arms.unlock_ended(runs).is_empty());
        assert_eq!(arms.unlock_ended(ended), [arm()]);
    }

    #[test]
    fn a_prompt_to_an_attached_arm_is_refused() {
        let arms = Arms::default();
        let (arm, _commands) = arms.add(
            &SessionId("api".to_string()),
            &RepoId("github.com/acme/api".to_string()),
            "fake",
        );
        arms.lock(&arm, Owner::Connection(1), tako()).unwrap();
        let prompt = QueuedPrompt::Yours("Hi".to_string());
        let error = arms.submit(&arm, prompt, Value::Null).unwrap_err();
        assert_eq!(error.code, code::ARM_BUSY);
    }
}
