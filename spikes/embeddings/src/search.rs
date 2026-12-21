use std::path::Path;
use std::time::Instant;

use anyhow::Result;
use serde_json::{Value, json};

use crate::args::ModelArgs;
use crate::bench::rounded;
use crate::embedder::{Embedder, Tokens, Vector, dot};
use crate::machine;
use crate::repo::{self, Chunk};

const HITS: usize = 3;
const QUERIES: [&str; 6] = [
    "remove API keys and passwords from what a tool prints",
    "write a file so a crash cannot leave it half written",
    "cut a source file into pieces for the search index",
    "decide if a shell command needs the user's permission",
    "check how fast the app starts",
    "how to space out reviews so you remember",
];

pub fn index_and_search(model: &ModelArgs, folder: &Path, batch: usize) -> Result<Value> {
    let load_before = machine::load_average();
    let start = Instant::now();
    let mut embedder = Embedder::load(model)?;
    let load_seconds = start.elapsed().as_secs_f64();

    let start = Instant::now();
    let repo = repo::read(folder)?;
    let mut texts = repo
        .chunks
        .iter()
        .map(|chunk| Ok((chunk, embedder.document_tokens(&chunk.text)?)))
        .collect::<Result<Vec<(&Chunk, Tokens)>>>()?;
    texts.sort_by_key(|(_, tokens)| tokens.len());
    let read_seconds = start.elapsed().as_secs_f64();

    let start = Instant::now();
    let mut vectors = Vec::with_capacity(texts.len());
    for group in texts.chunks(batch) {
        vectors
            .extend(embedder.embed(&group.iter().map(|(_, tokens)| tokens).collect::<Vec<_>>())?);
    }
    let embed_seconds = start.elapsed().as_secs_f64();
    let load_after = machine::load_average();

    let hits = QUERIES
        .iter()
        .map(|query| {
            let vector = embedder.embed_query(query)?;
            Ok(json!({ "query": query, "hits": best(&vector, &texts, &vectors) }))
        })
        .collect::<Result<Vec<Value>>>()?;
    Ok(json!({
        "quantization": format!("{:?}", model.quantization),
        "provider": format!("{:?}", model.provider),
        "batch": batch,
        "files": repo.files,
        "chunks": repo.chunks.len(),
        "load_average_before": load_before,
        "load_average_after": load_after,
        "load_seconds": rounded(load_seconds),
        "read_and_tokenize_seconds": rounded(read_seconds),
        "embed_seconds": rounded(embed_seconds),
        "chunks_per_second": rounded(repo.chunks.len() as f64 / embed_seconds),
        "memory": machine::footprint()?,
        "searches": hits,
    }))
}

fn best(query: &Vector, texts: &[(&Chunk, Tokens)], vectors: &[Vector]) -> Vec<String> {
    let mut scored: Vec<(f32, &Chunk)> = texts
        .iter()
        .zip(vectors)
        .map(|((chunk, _), vector)| (dot(query, vector), *chunk))
        .collect();
    scored.sort_by(|left, right| right.0.total_cmp(&left.0));
    scored
        .iter()
        .take(HITS)
        .map(|(score, chunk)| format!("{score:.3} {}:{}", chunk.path, chunk.start_line))
        .collect()
}
