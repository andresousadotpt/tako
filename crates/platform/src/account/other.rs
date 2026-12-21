use std::path::PathBuf;

const LOCALE: &str = "en_US.UTF-8";

pub fn temp_folder() -> Option<PathBuf> {
    None
}

pub fn ssh_agent() -> Option<PathBuf> {
    None
}

pub fn locale() -> String {
    LOCALE.to_string()
}
