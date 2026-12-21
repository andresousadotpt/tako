use std::time::Instant;

use anyhow::Result;
use serde_json::{Value, json};

use crate::args::{BenchOptions, ModelArgs};
use crate::embedder::{Embedder, Tokens};
use crate::machine;
use crate::repo;

const WARM_UP_QUERIES: usize = 3;
const QUERIES: [&str; 5] = [
    "where are secrets removed from tool output",
    "how does the daemon restart after a crash",
    "parse a cron schedule",
    "permission prompt keyboard shortcuts",
    "what happens when a settings file changes on disk",
];

pub fn run(model: &ModelArgs, options: &BenchOptions) -> Result<Value> {
    let load_before = machine::load_average();
    let memory_before = machine::footprint()?;
    let start = Instant::now();
    let mut embedder = Embedder::load(model)?;
    let load_ms = milliseconds(start);
    let memory_loaded = machine::footprint()?;

    let start = Instant::now();
    embedder.embed_query(QUERIES[0])?;
    let first_query_ms = milliseconds(start);
    for query in QUERIES.iter().take(WARM_UP_QUERIES) {
        embedder.embed_query(query)?;
    }
    let query_ms = time_queries(&mut embedder, options.queries)?;
    let memory_after_queries = machine::footprint()?;

    let repo = repo::read(&options.repo)?;
    let mut sample = repo::sample(&repo.chunks, options.sample)
        .into_iter()
        .map(|chunk| embedder.document_tokens(&chunk.text))
        .collect::<Result<Vec<Tokens>>>()?;
    sample.sort_by_key(Vec::len);
    let sample_tokens: usize = sample.iter().map(Vec::len).sum();

    let mut batches = Vec::new();
    for batch in &options.batches {
        let runs = (0..=options.runs)
            .map(|_| time_sample(&mut embedder, &sample, *batch))
            .collect::<Result<Vec<f64>>>()?;
        let measured = &runs[1..];
        let seconds = median(measured);
        batches.push(json!({
            "batch": batch,
            "warm_up_seconds": rounded(runs[0]),
            "seconds": measured.iter().copied().map(rounded).collect::<Vec<f64>>(),
            "chunks_per_second": rounded(sample.len() as f64 / seconds),
            "tokens_per_second": (sample_tokens as f64 / seconds).round(),
            "memory": machine::footprint()?,
            "load_average": machine::load_average(),
        }));
    }
    Ok(json!({
        "quantization": format!("{:?}", model.quantization),
        "provider": format!("{:?}", model.provider),
        "threads": model.threads,
        "fixed_shape": model.fixed_shape.map(|shape| format!("{}x{}", shape.batch, shape.tokens)),
        "max_tokens": model.max_tokens,
        "load_average_before": load_before,
        "load_ms": rounded(load_ms),
        "first_query_ms": rounded(first_query_ms),
        "query_ms": {
            "median": rounded(median(&query_ms)),
            "fastest": rounded(query_ms.iter().copied().fold(f64::INFINITY, f64::min)),
            "slowest": rounded(query_ms.iter().copied().fold(0.0, f64::max)),
        },
        "memory_before_load": memory_before,
        "memory_loaded": memory_loaded,
        "memory_after_queries": memory_after_queries,
        "sample_chunks": sample.len(),
        "sample_tokens": sample_tokens,
        "batches": batches,
    }))
}

fn time_queries(embedder: &mut Embedder, count: usize) -> Result<Vec<f64>> {
    QUERIES
        .iter()
        .cycle()
        .take(count)
        .map(|query| {
            let start = Instant::now();
            embedder.embed_query(query)?;
            Ok(milliseconds(start))
        })
        .collect()
}

fn time_sample(embedder: &mut Embedder, sample: &[Tokens], batch: usize) -> Result<f64> {
    let start = Instant::now();
    for texts in sample.chunks(batch) {
        embedder.embed(&texts.iter().collect::<Vec<&Tokens>>())?;
    }
    Ok(start.elapsed().as_secs_f64())
}

fn median(values: &[f64]) -> f64 {
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let middle = sorted.len() / 2;
    if sorted.len().is_multiple_of(2) {
        f64::midpoint(sorted[middle - 1], sorted[middle])
    } else {
        sorted[middle]
    }
}

fn milliseconds(start: Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1000.0
}

pub fn rounded(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}
