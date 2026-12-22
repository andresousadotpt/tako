use std::{fmt, io};

use tako_protocol::RpcError;

#[derive(Debug)]
pub enum Refusal {
    NotTheApp(io::Error),
    #[cfg(debug_assertions)]
    AppNotSigned,
}

impl Refusal {
    pub fn because(reason: &'static str) -> Refusal {
        Refusal::NotTheApp(io::Error::new(io::ErrorKind::PermissionDenied, reason))
    }

    pub fn answer(&self) -> RpcError {
        match self {
            Refusal::NotTheApp(_) => RpcError::only_the_app(),
            #[cfg(debug_assertions)]
            Refusal::AppNotSigned => RpcError::app_not_signed(),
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
            #[cfg(debug_assertions)]
            Refusal::AppNotSigned => {
                formatter.write_str("the development app isn't signed, or lets other code in")
            }
        }
    }
}
