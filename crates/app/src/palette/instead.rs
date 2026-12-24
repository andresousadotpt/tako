#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    pub title: String,
    pub detail: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Instead {
    Message(Message),
    WrongPattern(String),
    Finding(&'static str),
}

impl Instead {
    pub fn message(title: &str, detail: Option<String>) -> Instead {
        Instead::Message(Message {
            title: title.to_string(),
            detail,
        })
    }
}
