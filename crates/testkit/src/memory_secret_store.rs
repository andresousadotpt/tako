use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use tako_platform::secrets::{SecretError, SecretStore};

#[derive(Debug, Default)]
struct State {
    values: BTreeMap<String, String>,
    reads: usize,
    next_error: Option<SecretError>,
}

impl State {
    fn take_error(&mut self) -> Result<(), SecretError> {
        self.next_error.take().map_or(Ok(()), Err)
    }
}

#[derive(Debug, Default)]
pub struct MemorySecretStore {
    state: Mutex<State>,
}

impl MemorySecretStore {
    pub fn new() -> MemorySecretStore {
        MemorySecretStore::default()
    }

    pub fn fail_next(&self, error: SecretError) {
        self.state().next_error = Some(error);
    }

    pub fn reads(&self) -> usize {
        self.state().reads
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl SecretStore for MemorySecretStore {
    fn set(&self, name: &str, value: &str) -> Result<(), SecretError> {
        let mut state = self.state();
        state.take_error()?;
        state.values.insert(name.to_string(), value.to_string());
        Ok(())
    }

    fn contains(&self, name: &str) -> Result<bool, SecretError> {
        let mut state = self.state();
        state.take_error()?;
        Ok(state.values.contains_key(name))
    }

    fn delete(&self, name: &str) -> Result<(), SecretError> {
        let mut state = self.state();
        state.take_error()?;
        state
            .values
            .remove(name)
            .map(drop)
            .ok_or(SecretError::NotFound)
    }

    fn names(&self) -> Result<Vec<String>, SecretError> {
        let mut state = self.state();
        state.take_error()?;
        Ok(state.values.keys().cloned().collect())
    }

    fn value(&self, name: &str) -> Result<String, SecretError> {
        let mut state = self.state();
        state.take_error()?;
        state.reads += 1;
        state.values.get(name).cloned().ok_or(SecretError::NotFound)
    }
}

#[cfg(test)]
mod tests {
    use tako_platform::secrets;

    use super::*;

    #[test]
    fn sets_checks_and_deletes() {
        let store = MemorySecretStore::new();
        store.set("linear-token", "one").unwrap();
        assert!(store.contains("linear-token").unwrap());
        store.delete("linear-token").unwrap();
        assert!(!store.contains("linear-token").unwrap());
        assert_eq!(store.delete("linear-token"), Err(SecretError::NotFound));
    }

    #[test]
    fn fails_only_the_next_call() {
        let store = MemorySecretStore::new();
        let refused = SecretError::Refused("locked".to_string());
        store.fail_next(refused.clone());
        assert_eq!(store.set("linear-token", "one"), Err(refused));
        store.set("linear-token", "one").unwrap();
    }

    #[test]
    fn counts_only_value_reads() {
        let store = MemorySecretStore::new();
        store.set("linear-token", "one").unwrap();
        store.contains("linear-token").unwrap();
        store.names().unwrap();
        assert_eq!(store.reads(), 0);
        assert_eq!(secrets::values(&store).unwrap(), vec!["one".to_string()]);
        assert_eq!(store.reads(), 1);
    }
}
