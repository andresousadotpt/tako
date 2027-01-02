use std::path::PathBuf;

use tako_platform::only_holder;
use tako_protocol::CallError;
use tako_protocol::notifier::NotificationClickedParams;
use tako_protocol::types::ClientKind;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Click {
    pub takod: PathBuf,
    pub clicked: NotificationClickedParams,
}

impl Click {
    pub fn tell_takod(&self) -> Result<(), CallError> {
        let client = only_holder::connect(&self.takod).map_err(CallError::Io)?;
        client.hello(ClientKind::Notifier)?;
        client.say_it_was_clicked(&self.clicked)?;
        Ok(())
    }
}
