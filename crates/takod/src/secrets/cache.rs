use std::fmt;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use tako_platform::secrets::{self, SecretError, SecretStore};

pub struct CachedStore {
    store: Arc<dyn SecretStore>,
    values: Mutex<Option<Arc<[String]>>>,
}

impl CachedStore {
    pub fn new(store: Arc<dyn SecretStore>) -> CachedStore {
        CachedStore {
            store,
            values: Mutex::new(None),
        }
    }

    pub fn values(&self) -> Arc<[String]> {
        let mut cached = self.cached();
        if let Some(values) = cached.as_ref() {
            return Arc::clone(values);
        }
        match secrets::values(self.store.as_ref()) {
            Ok(values) => Arc::clone(cached.insert(values.into())),
            Err(_) => Arc::from([]),
        }
    }

    fn forget_values(&self) {
        *self.cached() = None;
    }

    fn cached(&self) -> MutexGuard<'_, Option<Arc<[String]>>> {
        self.values.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl fmt::Debug for CachedStore {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("CachedStore")
            .field("store", &self.store)
            .finish_non_exhaustive()
    }
}

impl SecretStore for CachedStore {
    fn set(&self, name: &str, value: &str) -> Result<(), SecretError> {
        let set = self.store.set(name, value);
        self.forget_values();
        set
    }

    fn contains(&self, name: &str) -> Result<bool, SecretError> {
        self.store.contains(name)
    }

    fn delete(&self, name: &str) -> Result<(), SecretError> {
        let deleted = self.store.delete(name);
        self.forget_values();
        deleted
    }

    fn names(&self) -> Result<Vec<String>, SecretError> {
        self.store.names()
    }

    fn value(&self, name: &str) -> Result<String, SecretError> {
        self.store.value(name)
    }
}

#[cfg(test)]
mod tests {
    use tako_testkit::MemorySecretStore;

    use super::*;

    fn cached_with(name: &str, value: &str) -> (CachedStore, Arc<MemorySecretStore>) {
        let memory = Arc::new(MemorySecretStore::new());
        memory.set(name, value).unwrap();
        let store: Arc<dyn SecretStore> = memory.clone();
        (CachedStore::new(store), memory)
    }

    #[test]
    fn reads_the_store_once() {
        let (cached, memory) = cached_with("linear-token", "first");
        assert_eq!(&*cached.values(), ["first"]);
        assert_eq!(&*cached.values(), ["first"]);
        assert_eq!(memory.reads(), 1);
    }

    #[test]
    fn reads_again_after_a_set_or_a_delete() {
        let (cached, _memory) = cached_with("linear-token", "first");
        cached.values();
        cached.set("linear-token", "second").unwrap();
        assert_eq!(&*cached.values(), ["second"]);
        cached.delete("linear-token").unwrap();
        assert!(cached.values().is_empty());
    }

    #[test]
    fn a_store_error_gives_no_values_and_tries_again() {
        let (cached, memory) = cached_with("linear-token", "first");
        memory.fail_next(SecretError::Refused("locked".to_string()));
        assert!(cached.values().is_empty());
        assert_eq!(&*cached.values(), ["first"]);
    }
}
