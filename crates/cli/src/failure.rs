use std::io;

use tako_protocol::{CallError, PROTOCOL};

pub const EXIT_OK: u8 = 0;
pub const EXIT_FAILED: u8 = 1;
pub const EXIT_MISMATCH: u8 = 2;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    pub code: u8,
    pub message: String,
}

impl Failure {
    pub fn new(message: impl Into<String>) -> Failure {
        Failure {
            code: EXIT_FAILED,
            message: message.into(),
        }
    }

    pub fn mismatch(takod_protocol: u32) -> Failure {
        Failure {
            code: EXIT_MISMATCH,
            message: format!(
                "takod runs protocol {takod_protocol}, but this tako needs {PROTOCOL}. Run `tako restart`, or open tako."
            ),
        }
    }
}

impl From<CallError> for Failure {
    fn from(error: CallError) -> Failure {
        Failure::new(error.to_string())
    }
}

impl From<io::Error> for Failure {
    fn from(error: io::Error) -> Failure {
        Failure::new(format!("Can't write to the terminal: {error}."))
    }
}
