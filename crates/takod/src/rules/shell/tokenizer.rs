use std::iter::Peekable;
use std::str::Chars;

use super::{Command, GaveUp};

const NULL_DEVICE: &str = "/dev/null";
const CLOSED_STREAM: &str = "-";

pub fn tokenize(line: &str) -> Result<Vec<Command>, GaveUp> {
    let mut tokenizer = Tokenizer::default();
    let mut characters = line.chars().peekable();
    while let Some(character) = characters.next() {
        tokenizer.take(character, &mut characters)?;
    }
    Ok(tokenizer.finish())
}

#[derive(Default)]
struct Tokenizer {
    commands: Vec<Command>,
    words: Command,
    word: String,
    in_word: bool,
}

impl Tokenizer {
    fn take(&mut self, character: char, rest: &mut Peekable<Chars>) -> Result<(), GaveUp> {
        match character {
            ' ' | '\t' => self.end_word(),
            '\n' | ';' => self.end_command(),
            '|' => {
                rest.next_if(|next| matches!(next, '|' | '&'));
                self.end_command();
            }
            '&' if rest.peek() == Some(&'>') => self.redirect_both_streams(rest)?,
            '&' => {
                rest.next_if_eq(&'&');
                self.end_command();
            }
            '>' | '<' => self.redirect_one_stream(character, rest)?,
            '\'' => self.single_quoted(rest)?,
            '"' => self.double_quoted(rest)?,
            '\\' => self.escaped(rest),
            '$' if matches!(rest.peek(), Some('(' | '{')) => return Err(GaveUp),
            '`' | '(' | ')' => return Err(GaveUp),
            '{' | '}' | '#' if !self.in_word => return Err(GaveUp),
            other => self.push(other),
        }
        Ok(())
    }

    fn push(&mut self, character: char) {
        self.word.push(character);
        self.in_word = true;
    }

    fn end_word(&mut self) {
        if self.in_word {
            self.words.push(std::mem::take(&mut self.word));
            self.in_word = false;
        }
    }

    fn end_command(&mut self) {
        self.end_word();
        if !self.words.is_empty() {
            self.commands.push(std::mem::take(&mut self.words));
        }
    }

    fn finish(mut self) -> Vec<Command> {
        self.end_command();
        self.commands
    }

    fn single_quoted(&mut self, rest: &mut Peekable<Chars>) -> Result<(), GaveUp> {
        self.in_word = true;
        loop {
            match rest.next() {
                Some('\'') => return Ok(()),
                Some(character) => self.word.push(character),
                None => return Err(GaveUp),
            }
        }
    }

    fn double_quoted(&mut self, rest: &mut Peekable<Chars>) -> Result<(), GaveUp> {
        self.in_word = true;
        loop {
            match rest.next() {
                Some('"') => return Ok(()),
                Some('`') | None => return Err(GaveUp),
                Some('$') if matches!(rest.peek(), Some('(' | '{')) => return Err(GaveUp),
                Some('\\') => match rest.next() {
                    Some(escaped @ ('"' | '\\' | '$' | '`')) => self.word.push(escaped),
                    Some('\n') => {}
                    Some(other) => {
                        self.word.push('\\');
                        self.word.push(other);
                    }
                    None => return Err(GaveUp),
                },
                Some(character) => self.word.push(character),
            }
        }
    }

    fn escaped(&mut self, rest: &mut Peekable<Chars>) {
        match rest.next() {
            Some('\n') | None => {}
            Some(character) => self.push(character),
        }
    }

    fn redirect_one_stream(
        &mut self,
        arrow: char,
        rest: &mut Peekable<Chars>,
    ) -> Result<(), GaveUp> {
        self.end_word_before_an_arrow();
        match (arrow, rest.peek()) {
            ('<', _) | (_, Some('(')) => Err(GaveUp),
            (_, Some('&')) => {
                rest.next();
                read_a_harmless_stream(rest)
            }
            _ => {
                rest.next_if_eq(&'>');
                read_the_null_device(rest)
            }
        }
    }

    fn redirect_both_streams(&mut self, rest: &mut Peekable<Chars>) -> Result<(), GaveUp> {
        self.end_word();
        rest.next();
        rest.next_if_eq(&'>');
        read_the_null_device(rest)
    }

    fn end_word_before_an_arrow(&mut self) {
        let names_the_stream = self.in_word && has_only_digits(&self.word);
        if names_the_stream {
            self.word.clear();
            self.in_word = false;
        } else {
            self.end_word();
        }
    }
}

fn read_a_harmless_stream(rest: &mut Peekable<Chars>) -> Result<(), GaveUp> {
    let target = read_target(rest);
    let is_a_stream = !target.is_empty() && has_only_digits(&target);
    if is_a_stream || target == CLOSED_STREAM || target == NULL_DEVICE {
        Ok(())
    } else {
        Err(GaveUp)
    }
}

fn read_the_null_device(rest: &mut Peekable<Chars>) -> Result<(), GaveUp> {
    if read_target(rest) == NULL_DEVICE {
        Ok(())
    } else {
        Err(GaveUp)
    }
}

fn has_only_digits(word: &str) -> bool {
    word.chars().all(|character| character.is_ascii_digit())
}

fn read_target(rest: &mut Peekable<Chars>) -> String {
    while rest
        .next_if(|character| *character == ' ' || *character == '\t')
        .is_some()
    {}
    let mut target = String::new();
    while let Some(character) =
        rest.next_if(|character| !character.is_whitespace() && !";|&<>()".contains(*character))
    {
        target.push(character);
    }
    target
}
