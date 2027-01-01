use std::path::Path;

use serde_json::Value;
use tako_protocol::rule::RuleScope;
use tako_protocol::storage::FileError;

use super::fields::Fields;
use crate::rules::scope::{Source, merge};

pub fn check(
    fields: &Fields,
    path: &Path,
    scope: RuleScope,
    lists: &Value,
) -> Result<(), FileError> {
    let source = Source {
        scope,
        file: Some(path.to_path_buf()),
        lists: lists.clone(),
    };
    let merged = merge(&[source]);
    match merged.broken.first() {
        None => Ok(()),
        Some(broken) if broken.text.is_empty() => {
            Err(fields.error_at(None, "permissions", broken.message.clone()))
        }
        Some(broken) => {
            let message = format!("{}: {}", broken.text, broken.message);
            Err(fields.error_at_text(&broken.text, message))
        }
    }
}
