use gpui::{Context, FocusHandle, SharedString, Window};
use tako_protocol::language_server::LanguageServerChoices;

use super::choice::{Answers, Choice};
use super::labels;

pub struct Form {
    pub repo: SharedString,
    pub choice: Choice,
    pub kind: Kind,
    pub keeps_answers: bool,
    pub focus: FocusHandle,
    pub is_sending: bool,
    pub save_error: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Choice,
    Review,
}

pub trait ShowsAForm: Sized + 'static {
    fn form(&mut self) -> Option<&mut Form>;
    fn send_the_choice(&mut self, window: &mut Window, cx: &mut Context<Self>);
    fn close_the_form(&mut self, window: &mut Window, cx: &mut Context<Self>);
    fn ask_an_agent_about_the_failed_save(&mut self, cx: &mut Context<Self>);

    fn change_the_choice(&mut self, change: impl FnOnce(&mut Choice), cx: &mut Context<Self>) {
        if let Some(form) = self.form().filter(|form| !form.is_sending) {
            change(&mut form.choice);
            cx.notify();
        }
    }
}

impl Kind {
    pub fn for_choice(self, choice: &Choice) -> Kind {
        match self {
            Kind::Review if choice.only_change().is_some() => Kind::Review,
            Kind::Review | Kind::Choice => Kind::Choice,
        }
    }
}

impl Form {
    pub fn new(repo: SharedString, choice: Choice, kind: Kind, focus: FocusHandle) -> Form {
        Form {
            repo,
            kind: kind.for_choice(&choice),
            choice,
            keeps_answers: false,
            focus,
            is_sending: false,
            save_error: None,
        }
    }

    pub fn with_kept_answers(mut self, answers: Answers) -> Form {
        self.choice.pick(answers);
        self.keeps_answers = true;
        self
    }

    pub fn title(&self) -> String {
        labels::when_may_it_run(self.choice.choices.language, &self.repo)
    }

    pub fn has_failed_save(&self) -> bool {
        self.save_error.is_some()
    }

    pub fn why_not_saved(&self) -> Option<String> {
        let why = self.save_error.as_ref()?;
        Some(match self.kind {
            Kind::Choice => labels::couldnt_save_your_choice(why),
            Kind::Review => labels::couldnt_save_your_answer(why),
        })
    }

    pub fn starts_to_send(&mut self) {
        self.is_sending = true;
        self.save_error = None;
    }

    pub fn wasnt_sent(&mut self, why: String) {
        self.is_sending = false;
        self.save_error = Some(why);
    }

    pub fn read_again(&mut self, choices: Result<LanguageServerChoices, String>) {
        self.is_sending = false;
        match choices {
            Ok(choices) => {
                self.choice = self.choice.with_new_choices(choices);
                self.kind = self.kind.for_choice(&self.choice);
            }
            Err(why) => self.save_error = Some(why),
        }
    }
}
