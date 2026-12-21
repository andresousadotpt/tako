use std::fs;
use std::path::{Path, PathBuf};

use tako_protocol::task::Task;

pub const SAMPLE_TASKS: [&str; 3] = ["plan-waiting", "plan-running", "compare-open"];

pub fn sample_task_path(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures/tasks")
        .join(format!("{name}.yaml"))
}

pub fn sample_task(name: &str) -> Task {
    let path = sample_task_path(name);
    let text = fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("can't read {}: {error}", path.display()));
    serde_saphyr::from_str(&text)
        .unwrap_or_else(|error| panic!("can't parse {}: {error}", path.display()))
}
