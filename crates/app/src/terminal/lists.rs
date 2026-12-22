use std::collections::BTreeMap;

use tako_protocol::terminal::{Terminal, TerminalChanged};
use tako_protocol::types::{SessionId, TerminalId};

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TerminalKey {
    pub takod_run: u32,
    pub terminal: TerminalId,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListedTerminal {
    pub key: TerminalKey,
    pub terminal: Terminal,
    pub is_gone: bool,
}

impl ListedTerminal {
    pub fn runs(&self) -> bool {
        !self.is_gone && self.terminal.exit.is_none()
    }

    pub fn ended_in_a_crash(&self) -> bool {
        self.is_gone && self.terminal.exit.is_none()
    }
}

#[derive(Debug, Default)]
pub struct TerminalLists {
    sessions: BTreeMap<SessionId, Vec<ListedTerminal>>,
    takod: Option<u32>,
    takod_run: u32,
}

impl TerminalLists {
    pub fn of(&self, session: &SessionId) -> &[ListedTerminal] {
        self.sessions.get(session).map_or(&[], Vec::as_slice)
    }

    pub fn find(&self, session: &SessionId, key: &TerminalKey) -> Option<&ListedTerminal> {
        self.of(session).iter().find(|listed| &listed.key == key)
    }

    pub fn key_of(&self, terminal: &TerminalId) -> TerminalKey {
        TerminalKey {
            takod_run: self.takod_run,
            terminal: terminal.clone(),
        }
    }

    pub fn meet_takod(&mut self, pid: u32, crashed: bool) {
        let is_the_same = self.takod.replace(pid).is_none_or(|before| before == pid);
        if is_the_same {
            return;
        }
        self.takod_run += 1;
        if crashed {
            for listed in self.sessions.values_mut().flatten() {
                listed.is_gone = true;
            }
        } else {
            self.sessions.clear();
        }
    }

    pub fn replace(&mut self, changed: TerminalChanged) {
        let listed: Vec<ListedTerminal> = changed
            .terminals
            .into_iter()
            .map(|terminal| self.listed(terminal))
            .collect();
        let terminals = self.sessions.entry(changed.session).or_default();
        terminals.retain(|listed| listed.is_gone);
        terminals.extend(listed);
    }

    pub fn add(&mut self, terminal: Terminal) {
        let listed = self.listed(terminal);
        let terminals = self
            .sessions
            .entry(listed.terminal.session.clone())
            .or_default();
        if !terminals.iter().any(|known| known.key == listed.key) {
            terminals.push(listed);
        }
    }

    pub fn remove(&mut self, session: &SessionId, key: &TerminalKey) {
        if let Some(terminals) = self.sessions.get_mut(session) {
            terminals.retain(|listed| &listed.key != key);
        }
    }

    pub fn forget(&mut self, session: &SessionId) {
        self.sessions.remove(session);
    }

    fn listed(&self, terminal: Terminal) -> ListedTerminal {
        ListedTerminal {
            key: self.key_of(&terminal.terminal),
            terminal,
            is_gone: false,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use tako_protocol::terminal::TerminalExit;

    use super::*;

    const FIRST_TAKOD: u32 = 100;
    const NEXT_TAKOD: u32 = 200;

    fn api() -> SessionId {
        SessionId("api".to_string())
    }

    fn terminal(id: &str, exit: Option<TerminalExit>) -> Terminal {
        Terminal {
            terminal: TerminalId(id.to_string()),
            session: api(),
            folder: PathBuf::from("/w/api"),
            arm: None,
            title: "zsh".to_string(),
            program: None,
            exit,
        }
    }

    fn changed(terminals: Vec<Terminal>) -> TerminalChanged {
        TerminalChanged {
            session: api(),
            terminals,
        }
    }

    fn lists() -> TerminalLists {
        let mut lists = TerminalLists::default();
        lists.meet_takod(FIRST_TAKOD, false);
        lists.replace(changed(vec![
            terminal("1", None),
            terminal("2", Some(TerminalExit::Code(1))),
        ]));
        lists
    }

    #[test]
    fn a_new_list_replaces_the_old_one() {
        let mut lists = lists();
        lists.replace(changed(vec![terminal("3", None)]));
        let ids: Vec<&str> = lists
            .of(&api())
            .iter()
            .map(|listed| listed.terminal.terminal.0.as_str())
            .collect();
        assert_eq!(ids, ["3"]);
    }

    #[test]
    fn a_lost_link_to_the_same_takod_ends_nothing() {
        let mut lists = lists();
        lists.meet_takod(FIRST_TAKOD, true);
        assert!(lists.of(&api())[0].runs());
    }

    #[test]
    fn a_crash_keeps_the_terminals_and_says_which_ones_it_ended() {
        let mut lists = lists();
        lists.meet_takod(NEXT_TAKOD, true);
        let ended: Vec<bool> = lists
            .of(&api())
            .iter()
            .map(ListedTerminal::ended_in_a_crash)
            .collect();
        assert_eq!(ended, [true, false]);
    }

    #[test]
    fn the_next_takod_can_use_the_same_ids_again() {
        let mut lists = lists();
        lists.meet_takod(NEXT_TAKOD, true);
        lists.replace(changed(vec![terminal("1", None)]));
        let listed = lists.of(&api());
        assert_eq!(listed.len(), 3);
        assert!(listed[0].ended_in_a_crash());
        assert!(listed[2].runs());
        assert_ne!(listed[0].key, listed[2].key);
    }

    #[test]
    fn a_restart_you_agreed_to_leaves_nothing() {
        let mut lists = lists();
        lists.meet_takod(NEXT_TAKOD, false);
        assert!(lists.of(&api()).is_empty());
    }

    #[test]
    fn adding_a_terminal_twice_lists_it_once() {
        let mut lists = lists();
        lists.add(terminal("3", None));
        lists.add(terminal("3", None));
        assert_eq!(lists.of(&api()).len(), 3);
    }
}
