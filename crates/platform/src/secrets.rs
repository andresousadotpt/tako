use std::fmt;
use std::sync::Arc;

#[cfg(target_os = "macos")]
mod keychain;

#[cfg(target_os = "macos")]
pub use keychain::KeychainStore;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SecretError {
    NotFound,
    NoStore,
    Refused(String),
}

impl fmt::Display for SecretError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SecretError::NotFound => formatter.write_str("no secret with that name"),
            SecretError::NoStore => formatter.write_str("this system has none"),
            SecretError::Refused(reason) => formatter.write_str(reason),
        }
    }
}

impl std::error::Error for SecretError {}

pub trait SecretStore: Send + Sync + fmt::Debug {
    fn set(&self, name: &str, value: &str) -> Result<(), SecretError>;
    fn contains(&self, name: &str) -> Result<bool, SecretError>;
    fn delete(&self, name: &str) -> Result<(), SecretError>;
    fn names(&self) -> Result<Vec<String>, SecretError>;
    fn value(&self, name: &str) -> Result<String, SecretError>;
}

pub fn values(store: &dyn SecretStore) -> Result<Vec<String>, SecretError> {
    store
        .names()?
        .iter()
        .map(|name| store.value(name))
        .collect()
}

#[derive(Debug, Default, Clone, Copy)]
pub struct NoStore;

impl SecretStore for NoStore {
    fn set(&self, _name: &str, _value: &str) -> Result<(), SecretError> {
        Err(SecretError::NoStore)
    }

    fn contains(&self, _name: &str) -> Result<bool, SecretError> {
        Err(SecretError::NoStore)
    }

    fn delete(&self, _name: &str) -> Result<(), SecretError> {
        Err(SecretError::NoStore)
    }

    fn names(&self) -> Result<Vec<String>, SecretError> {
        Err(SecretError::NoStore)
    }

    fn value(&self, _name: &str) -> Result<String, SecretError> {
        Err(SecretError::NoStore)
    }
}

#[cfg(target_os = "macos")]
pub fn platform_store() -> Arc<dyn SecretStore> {
    Arc::new(KeychainStore)
}

#[cfg(not(target_os = "macos"))]
pub fn platform_store() -> Arc<dyn SecretStore> {
    Arc::new(NoStore)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_store_refuses_every_call() {
        let store = NoStore;
        assert_eq!(store.set("token", "value"), Err(SecretError::NoStore));
        assert_eq!(store.contains("token"), Err(SecretError::NoStore));
        assert_eq!(store.delete("token"), Err(SecretError::NoStore));
        assert_eq!(values(&store), Err(SecretError::NoStore));
    }
}
