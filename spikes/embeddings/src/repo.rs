use std::fs;
use std::path::Path;

use anyhow::Result;
use ignore::WalkBuilder;
use serde_json::{Value, json};

use crate::args::ModelArgs;
use crate::embedder::{load_tokenizer, tokens};

const WINDOW_LINES: usize = 60;
const MAX_FILE_BYTES: u64 = 1024 * 1024;
const BINARY_CHECK_BYTES: usize = 8 * 1024;

pub struct Chunk {
    pub path: String,
    pub start_line: usize,
    pub text: String,
}

pub struct Repo {
    pub files: usize,
    pub chunks: Vec<Chunk>,
}

pub fn read(folder: &Path) -> Result<Repo> {
    let mut files = 0;
    let mut chunks = Vec::new();
    for entry in WalkBuilder::new(folder)
        .sort_by_file_path(Path::cmp)
        .build()
    {
        let entry = entry?;
        let is_small_file = entry.file_type().is_some_and(|kind| kind.is_file())
            && entry.metadata()?.len() <= MAX_FILE_BYTES;
        if !is_small_file {
            continue;
        }
        let bytes = fs::read(entry.path())?;
        if bytes.iter().take(BINARY_CHECK_BYTES).any(|byte| *byte == 0) {
            continue;
        }
        let path = entry
            .path()
            .strip_prefix(folder)?
            .to_string_lossy()
            .into_owned();
        let before = chunks.len();
        chunks.extend(cut(&path, &String::from_utf8_lossy(&bytes)));
        files += usize::from(chunks.len() > before);
    }
    Ok(Repo { files, chunks })
}

fn cut(path: &str, text: &str) -> Vec<Chunk> {
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    lines
        .chunks(WINDOW_LINES)
        .enumerate()
        .map(|(window, lines)| Chunk {
            path: path.to_string(),
            start_line: window * WINDOW_LINES + 1,
            text: format!("{path}\n{}", lines.concat()),
        })
        .collect()
}

pub fn sample(chunks: &[Chunk], count: usize) -> Vec<&Chunk> {
    let count = count.min(chunks.len());
    (0..count)
        .map(|index| &chunks[index * chunks.len() / count])
        .collect()
}

pub fn describe(model: &ModelArgs, folder: &Path) -> Result<Value> {
    let repo = read(folder)?;
    let tokenizer = load_tokenizer(model)?;
    let mut lengths = repo
        .chunks
        .iter()
        .map(|chunk| Ok(tokens(&tokenizer, &chunk.text)?.len()))
        .collect::<Result<Vec<usize>>>()?;
    lengths.sort_unstable();
    let at = |percent: usize| lengths[(lengths.len() - 1) * percent / 100];
    Ok(json!({
        "files": repo.files,
        "chunks": repo.chunks.len(),
        "max_tokens": model.max_tokens,
        "tokens": lengths.iter().sum::<usize>(),
        "mean_tokens": lengths.iter().sum::<usize>() / lengths.len(),
        "median_tokens": at(50),
        "p90_tokens": at(90),
        "longest_tokens": at(100),
        "chunks_at_the_limit": lengths.iter().filter(|length| **length >= model.max_tokens).count(),
    }))
}
