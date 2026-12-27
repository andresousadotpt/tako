use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "source")]
pub enum DefinitionPlace {
    Shipped,
    Yours { path: PathBuf },
    Repo { folder: PathBuf, path: PathBuf },
}
