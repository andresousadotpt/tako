pub mod cache;
pub mod fill;

use std::sync::Arc;

use serde_json::Value;
use tako_platform::secrets::{SecretError, SecretStore};
use tako_protocol::types::{Empty, SecretCheckResult};
use tako_protocol::{RpcError, method};

use crate::params::field;

pub const MAX_NAME_CHARS: usize = 64;

#[derive(PartialEq, Eq)]
pub enum SecretCall {
    Set { name: String, value: String },
    Check { name: String },
    Delete { name: String },
}

impl SecretCall {
    pub fn read(method: &str, params: Option<&Value>) -> Result<SecretCall, RpcError> {
        let name = read_name(params)?;
        match method {
            method::SECRET_SET => Ok(SecretCall::Set {
                name,
                value: read_value(params)?,
            }),
            method::SECRET_CHECK => Ok(SecretCall::Check { name }),
            method::SECRET_DELETE => Ok(SecretCall::Delete { name }),
            other => Err(RpcError::method_not_found(other)),
        }
    }

    pub fn changes_store(&self) -> bool {
        !matches!(self, SecretCall::Check { .. })
    }

    pub async fn run(self, store: Arc<dyn SecretStore>) -> Result<Value, RpcError> {
        tokio::task::spawn_blocking(move || self.run_on(store.as_ref()))
            .await
            .map_err(|error| RpcError::internal(error.to_string()))?
    }

    fn run_on(self, store: &dyn SecretStore) -> Result<Value, RpcError> {
        match self {
            SecretCall::Set { name, value } => store
                .set(&name, &value)
                .map_err(|error| store_error(&name, error))
                .and_then(|()| to_value(Empty {})),
            SecretCall::Check { name } => store
                .contains(&name)
                .map_err(|error| store_error(&name, error))
                .and_then(|exists| to_value(SecretCheckResult { exists })),
            SecretCall::Delete { name } => store
                .delete(&name)
                .map_err(|error| store_error(&name, error))
                .and_then(|()| to_value(Empty {})),
        }
    }
}

fn read_name(params: Option<&Value>) -> Result<String, RpcError> {
    let name: String = field(params, "name")?;
    if is_valid_name(&name) {
        Ok(name)
    } else {
        Err(RpcError::invalid_params("name"))
    }
}

fn read_value(params: Option<&Value>) -> Result<String, RpcError> {
    let value: String = field(params, "value")?;
    if value.is_empty() {
        Err(RpcError::invalid_params("value"))
    } else {
        Ok(value)
    }
}

pub fn is_valid_name(name: &str) -> bool {
    let has_valid_length = (1..=MAX_NAME_CHARS).contains(&name.len());
    let has_valid_chars = name
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || b"-_.".contains(&byte));
    has_valid_length && has_valid_chars
}

fn store_error(name: &str, error: SecretError) -> RpcError {
    match error {
        SecretError::NotFound => RpcError::not_found("secret", name),
        other => RpcError::secret_store(other),
    }
}

fn to_value(result: impl serde::Serialize) -> Result<Value, RpcError> {
    serde_json::to_value(result).map_err(|error| RpcError::internal(error.to_string()))
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use tako_protocol::code;
    use tako_protocol::types::InvalidParamsData;

    use super::*;

    fn failed_field(method: &str, params: Value) -> String {
        let Err(error) = SecretCall::read(method, Some(&params)) else {
            panic!("{params} was taken");
        };
        assert_eq!(error.code, code::INVALID_PARAMS);
        error.data_as::<InvalidParamsData>().unwrap().field
    }

    #[test]
    fn takes_names_like_a_keychain_reference() {
        assert!(is_valid_name("linear-token"));
        assert!(is_valid_name("GITHUB_TOKEN"));
        assert!(is_valid_name("sentry.dsn"));
    }

    #[test]
    fn refuses_an_empty_long_or_odd_name() {
        assert!(!is_valid_name(""));
        assert!(!is_valid_name(&"a".repeat(MAX_NAME_CHARS + 1)));
        assert!(!is_valid_name("linear token"));
        assert!(!is_valid_name("../token"));
    }

    #[test]
    fn a_bad_name_names_the_name_field() {
        let params = json!({"name": "a b", "value": "x"});
        assert_eq!(failed_field(method::SECRET_SET, params), "name");
    }

    #[test]
    fn set_needs_a_value() {
        let params = json!({"name": "linear-token", "value": ""});
        assert_eq!(failed_field(method::SECRET_SET, params), "value");
        let params = json!({"name": "linear-token"});
        assert_eq!(failed_field(method::SECRET_SET, params), "value");
    }

    #[test]
    fn check_and_delete_need_only_a_name() {
        let params = json!({"name": "linear-token"});
        let name = "linear-token".to_string();
        assert!(
            SecretCall::read(method::SECRET_CHECK, Some(&params)).unwrap()
                == SecretCall::Check { name: name.clone() }
        );
        assert!(
            SecretCall::read(method::SECRET_DELETE, Some(&params)).unwrap()
                == SecretCall::Delete { name }
        );
    }

    #[test]
    fn a_missing_secret_is_not_found() {
        let error = store_error("linear-token", SecretError::NotFound);
        assert_eq!(error.code, code::NOT_FOUND);
    }

    #[test]
    fn a_store_failure_has_its_own_code() {
        let error = store_error("linear-token", SecretError::NoStore);
        assert_eq!(error.code, code::SECRET_STORE);
    }
}
