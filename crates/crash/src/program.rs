#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Program {
    Takod,
    App,
    Cli,
    Notifier,
}

impl Program {
    pub fn name(self) -> &'static str {
        match self {
            Program::Takod => "takod",
            Program::App => "app",
            Program::Cli => "CLI",
            Program::Notifier => "notifier",
        }
    }
}
