use std::io;

use tako_platform::system_protection::SystemProtection;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FixedSystemProtection {
    On,
    Off,
    Unknown,
}

impl SystemProtection for FixedSystemProtection {
    fn is_on(&self) -> io::Result<bool> {
        match self {
            FixedSystemProtection::On => Ok(true),
            FixedSystemProtection::Off => Ok(false),
            FixedSystemProtection::Unknown => Err(io::Error::from(io::ErrorKind::Unsupported)),
        }
    }
}
