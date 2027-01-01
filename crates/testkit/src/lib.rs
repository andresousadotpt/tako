pub mod fake_agent;
pub mod fake_cli;
pub mod fake_language_server;
pub mod fake_model;
mod fake_pull_requests;
mod fake_takod;
pub mod file_server;
mod fixed_power_mode;
mod fixed_system_protection;
pub mod http;
pub mod mac_keys;
mod memory_secret_store;
pub mod process;
pub mod sample;
mod sample_blank;
mod sample_edits;
mod sample_explain;
mod sample_lesson;
mod sample_loop;
mod sample_pull_requests;
mod sample_task;
mod sample_trace;

use std::path::{Path, PathBuf};

use tako_protocol::home::{self, MAX_SOCKET_PATH_BYTES};
use tempfile::TempDir;

pub use fake_takod::{FAKE_PID, FakeTakod, THE_ASKED_FUNCTION};
pub use fixed_power_mode::FixedPowerMode;
pub use fixed_system_protection::FixedSystemProtection;
pub use memory_secret_store::MemorySecretStore;
pub use sample_blank::{sample_blank, sample_task_with_a_blank};
pub use sample_edits::{places_of, rename_in};
pub use sample_explain::{REASONS, SENTENCE, one_gap, sample_explain, sample_reasons};
pub use sample_lesson::{
    LESSON, LessonMoment, sample_check, sample_due_item, sample_lesson, sample_line_of_code,
    sample_versions,
};
pub use sample_loop::{
    LoopMoment, YOUR_SUMMARY, sample_debug_loop, sample_evidence, sample_loop,
    sample_loop_with_every_arm_off, sample_loop_with_every_step_done,
};
pub use sample_pull_requests::{
    SAMPLE_SUMMARY, sample_failed_step, sample_opened, sample_pull_requests, sample_secret,
};
pub use sample_task::{SAMPLE_TASKS, sample_task, sample_task_path};
pub use sample_trace::{FIRST_CHANGE, GOAL, TraceMoment, asks_after, sample_trace};

pub fn git_with_no_settings() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/git/no-settings.sh")
}

pub struct TempHome {
    folder: TempDir,
}

impl TempHome {
    pub fn new() -> TempHome {
        let folder = tempfile::Builder::new()
            .prefix("tako-")
            .tempdir()
            .expect("can't make a temp tako home");
        let temp_home = TempHome { folder };
        temp_home.assert_socket_path_fits();
        temp_home
    }

    pub fn path(&self) -> &Path {
        self.folder.path()
    }

    pub fn socket_path(&self) -> PathBuf {
        home::socket_path(self.path())
    }

    fn assert_socket_path_fits(&self) {
        let socket = self.socket_path();
        assert!(
            home::socket_path_fits(&socket),
            "The temp socket path {} is {} bytes, over the limit of {MAX_SOCKET_PATH_BYTES}. Set TMPDIR to a shorter folder.",
            socket.display(),
            socket.as_os_str().len()
        );
    }
}

impl Default for TempHome {
    fn default() -> TempHome {
        TempHome::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn makes_a_folder_and_deletes_it_when_dropped() {
        let temp_home = TempHome::new();
        let path = temp_home.path().to_path_buf();
        assert!(path.is_dir());
        drop(temp_home);
        assert!(!path.exists());
    }

    #[test]
    fn its_socket_path_fits() {
        assert!(home::socket_path_fits(&TempHome::new().socket_path()));
    }
}
