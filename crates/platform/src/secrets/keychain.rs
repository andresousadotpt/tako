use std::collections::HashMap;

use apple_native_keyring_store::keychain::{Cred, MacKeychainDomain, Store};
use keyring_core::api::CredentialStoreApi;
use keyring_core::{Entry, Error};

use super::{SecretError, SecretStore};

pub const SERVICE: &str = "io.github.andresousadotpt.tako";

#[derive(Debug, Default, Clone, Copy)]
pub struct KeychainStore;

impl KeychainStore {
    fn entry(name: &str) -> Result<Entry, SecretError> {
        Cred::build(MacKeychainDomain::User, SERVICE, name).map_err(to_secret_error)
    }

    fn search(name: Option<&str>) -> Result<Vec<Entry>, SecretError> {
        let mut spec = HashMap::from([("service", SERVICE)]);
        if let Some(name) = name {
            spec.insert("user", name);
        }
        Store::new()
            .and_then(|store| store.search(&spec))
            .map_err(to_secret_error)
    }
}

impl SecretStore for KeychainStore {
    fn set(&self, name: &str, value: &str) -> Result<(), SecretError> {
        KeychainStore::entry(name)?
            .set_password(value)
            .map_err(to_secret_error)
    }

    fn contains(&self, name: &str) -> Result<bool, SecretError> {
        Ok(!KeychainStore::search(Some(name))?.is_empty())
    }

    fn delete(&self, name: &str) -> Result<(), SecretError> {
        KeychainStore::entry(name)?
            .delete_credential()
            .map_err(to_secret_error)
    }

    fn names(&self) -> Result<Vec<String>, SecretError> {
        let entries = KeychainStore::search(None)?;
        Ok(entries
            .iter()
            .filter_map(Entry::get_specifiers)
            .map(|(_, name)| name)
            .collect())
    }

    fn value(&self, name: &str) -> Result<String, SecretError> {
        KeychainStore::entry(name)?
            .get_password()
            .map_err(to_secret_error)
    }
}

fn to_secret_error(error: Error) -> SecretError {
    match error {
        Error::NoEntry => SecretError::NotFound,
        Error::BadEncoding(_) => SecretError::Refused("the value isn't UTF-8".to_string()),
        other => SecretError::Refused(other.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_item_is_not_found() {
        assert_eq!(to_secret_error(Error::NoEntry), SecretError::NotFound);
    }

    #[test]
    fn a_bad_encoding_never_shows_the_bytes() {
        let error = to_secret_error(Error::BadEncoding(b"sample".to_vec()));
        assert!(!error.to_string().contains("sample"));
    }
}
