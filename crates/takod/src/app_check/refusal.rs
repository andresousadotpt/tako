use std::{fmt, io};

use tako_protocol::{RpcError, method};

#[derive(Debug)]
pub enum Refusal {
    NotTheApp(io::Error),
    SystemProtectionIsOff,
    SystemProtectionIsOffForPushes,
    SystemProtectionIsOffForUndo,
    SystemProtectionIsOffForANewRepo,
    SystemProtectionIsOffForASave,
    #[cfg(debug_assertions)]
    NotTheDevelopmentApp(&'static str),
}

impl Refusal {
    pub fn because(reason: &'static str) -> Refusal {
        Refusal::NotTheApp(io::Error::new(io::ErrorKind::PermissionDenied, reason))
    }

    pub fn without_system_protection(wanted: Option<&str>) -> Refusal {
        if wanted.is_some_and(method::is_about_pull_requests) {
            Refusal::SystemProtectionIsOffForPushes
        } else if wanted.is_some_and(method::is_about_your_folder) {
            Refusal::SystemProtectionIsOffForUndo
        } else if wanted == Some(method::REPO_MAKE) {
            Refusal::SystemProtectionIsOffForANewRepo
        } else if wanted == Some(method::SCRATCH_SAVE_AS) {
            Refusal::SystemProtectionIsOffForASave
        } else {
            Refusal::SystemProtectionIsOff
        }
    }

    pub fn answer(&self) -> RpcError {
        match self {
            Refusal::NotTheApp(_) => RpcError::only_the_app(),
            Refusal::SystemProtectionIsOff => RpcError::system_protection_is_off(),
            Refusal::SystemProtectionIsOffForPushes => {
                RpcError::system_protection_is_off_for_pushes()
            }
            Refusal::SystemProtectionIsOffForUndo => RpcError::system_protection_is_off_for_undo(),
            Refusal::SystemProtectionIsOffForANewRepo => {
                RpcError::system_protection_is_off_for_a_new_repo()
            }
            Refusal::SystemProtectionIsOffForASave => {
                RpcError::system_protection_is_off_for_a_save()
            }
            #[cfg(debug_assertions)]
            Refusal::NotTheDevelopmentApp(_) => RpcError::only_the_development_app(),
        }
    }
}

impl From<io::Error> for Refusal {
    fn from(error: io::Error) -> Refusal {
        Refusal::NotTheApp(error)
    }
}

impl fmt::Display for Refusal {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Refusal::NotTheApp(error) => error.fmt(formatter),
            Refusal::SystemProtectionIsOff
            | Refusal::SystemProtectionIsOffForPushes
            | Refusal::SystemProtectionIsOffForUndo
            | Refusal::SystemProtectionIsOffForANewRepo
            | Refusal::SystemProtectionIsOffForASave => {
                formatter.write_str("System Integrity Protection is off")
            }
            #[cfg(debug_assertions)]
            Refusal::NotTheDevelopmentApp(reason) => formatter.write_str(reason),
        }
    }
}
