use std::collections::HashMap;
use std::env;
use std::fs;
use std::io::{self, BufRead, Write};

use tako_protocol::meaning::{ModelAnswer, ModelAsk, VECTOR_BYTES};

const SAME: &str = "same:";
const QUITS_AT: &str = "quits at:";

#[derive(Debug, Default)]
struct Script {
    same: HashMap<String, String>,
    quits_at: Option<String>,
}

pub fn run() -> io::Result<()> {
    let model = env::args_os()
        .nth(1)
        .ok_or_else(|| io::Error::from(io::ErrorKind::InvalidInput))?;
    let script = Script::read(&fs::read_to_string(model)?);
    answer(&ModelAnswer::Ready)?;
    for line in io::stdin().lock().lines() {
        let (ModelAsk::Document(text) | ModelAsk::Query(text)) = serde_json::from_str(&line?)?;
        if script
            .quits_at
            .as_ref()
            .is_some_and(|word| text.contains(word))
        {
            return Ok(());
        }
        answer(&ModelAnswer::Vector(script.vector(&text)))?;
    }
    Ok(())
}

fn answer(answer: &ModelAnswer) -> io::Result<()> {
    let mut stdout = io::stdout().lock();
    serde_json::to_writer(&mut stdout, answer)?;
    stdout.write_all(b"\n")?;
    stdout.flush()
}

impl Script {
    fn read(text: &str) -> Script {
        let mut script = Script::default();
        for line in text.lines() {
            if let Some(words) = line.strip_prefix(SAME) {
                let mut words = words.split_whitespace();
                let first = words.next().unwrap_or_default().to_string();
                script
                    .same
                    .extend(words.map(|word| (word.to_string(), first.clone())));
            } else if let Some(word) = line.strip_prefix(QUITS_AT) {
                script.quits_at = Some(word.trim().to_string());
            }
        }
        script
    }

    fn vector(&self, text: &str) -> Vec<i8> {
        let mut vector = vec![0_i8; VECTOR_BYTES];
        let words = text
            .split(|letter: char| !letter.is_alphanumeric())
            .filter(|word| !word.is_empty())
            .map(str::to_lowercase);
        for word in words {
            let word = self.same.get(&word).unwrap_or(&word);
            vector[place_of(word)] = 100;
        }
        vector
    }
}

fn place_of(word: &str) -> usize {
    word.bytes().fold(7_usize, |place, byte| {
        (place * 31 + usize::from(byte)) % VECTOR_BYTES
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_that_mean_the_same_have_one_place() {
        let script = Script::read("same: wait slow\nquits at: BOOM\n");
        assert_eq!(script.vector("Slow!"), script.vector("wait"));
        assert_ne!(script.vector("fast"), script.vector("wait"));
        assert_eq!(script.quits_at.as_deref(), Some("BOOM"));
    }
}
