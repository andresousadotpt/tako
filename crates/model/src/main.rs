use std::env;
use std::error::Error;
use std::io::{self, BufRead, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use tako_protocol::meaning::{ModelAnswer, ModelAsk};

use crate::embedder::Embedder;

mod embedder;
mod engine;
mod vector;

type Failure = Box<dyn Error + Send + Sync>;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), Failure> {
    let mut files = env::args_os().skip(1).map(PathBuf::from);
    let (Some(model), Some(tokenizer)) = (files.next(), files.next()) else {
        return Err("Give the model file, then the tokenizer file.".into());
    };
    let mut embedder = match Embedder::load(&model, &tokenizer) {
        Ok(embedder) => embedder,
        Err(error) => return answer(&ModelAnswer::Failed(error.to_string())),
    };
    answer(&ModelAnswer::Ready)?;
    for line in io::stdin().lock().lines() {
        let found = match serde_json::from_str(&line?)? {
            ModelAsk::Document(text) => embedder.document(&text),
            ModelAsk::Query(text) => embedder.query(&text),
        };
        answer(&match found {
            Ok(vector) => ModelAnswer::Vector(vector),
            Err(error) => ModelAnswer::Failed(error.to_string()),
        })?;
    }
    Ok(())
}

fn answer(answer: &ModelAnswer) -> Result<(), Failure> {
    let mut stdout = io::stdout().lock();
    serde_json::to_writer(&mut stdout, answer)?;
    stdout.write_all(b"\n")?;
    stdout.flush()?;
    Ok(())
}
