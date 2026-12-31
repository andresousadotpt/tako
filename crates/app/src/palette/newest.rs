#[derive(Debug, Default)]
pub struct NewestText {
    wanted: Option<String>,
    asked: Option<String>,
    answered: Option<String>,
}

impl NewestText {
    pub fn clear(&mut self) {
        self.wanted = None;
        self.answered = None;
    }

    pub fn want(&mut self, text: String) {
        self.wanted = Some(text);
    }

    pub fn next_to_ask(&mut self) -> Option<String> {
        if self.asked.is_some() || self.wanted == self.answered {
            return None;
        }
        self.asked = self.wanted.clone();
        self.asked.clone()
    }

    pub fn take_asked(&mut self) -> Option<String> {
        let asked = self.asked.take();
        asked.filter(|asked| self.wanted.as_ref() == Some(asked))
    }

    pub fn is_answered(&mut self, asked: String) {
        self.answered = Some(asked);
    }
}
