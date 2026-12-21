use std::path::Path;

use anyhow::Result;
use serde_json::{Value, json};

use crate::args::ModelArgs;
use crate::embedder::{Embedder, Tokens, dot};
use crate::model::{Provider, Quantization};
use crate::repo;

const CARD_QUERIES: [&str; 2] = ["What is the capital of China?", "Explain gravity"];
const CARD_DOCUMENTS: [&str; 2] = [
    "The capital of China is Beijing.",
    "Gravity is a force that attracts two bodies towards each other. It gives weight to physical objects and is responsible for the movement of planets around the sun.",
];
const CARD_SCORES: [[f32; 2]; 2] = [[0.7646, 0.1414], [0.1355, 0.6000]];

struct Case {
    query: &'static str,
    related: &'static str,
    unrelated: &'static str,
}

const CASES: [Case; 5] = [
    Case {
        query: "retry a request with a growing delay",
        related: "async fn send(req: Request) -> Result<Response> {\n    let mut wait = Duration::from_millis(100);\n    loop {\n        match client.execute(req.clone()).await {\n            Ok(res) => return Ok(res),\n            Err(_) => { sleep(wait).await; wait *= 2; }\n        }\n    }\n}",
        unrelated: "fn draw_circle(canvas: &mut Canvas, center: Point, radius: f32) {\n    canvas.arc(center, radius, 0.0, TAU);\n    canvas.fill();\n}",
    },
    Case {
        query: "check that a password matches its hash",
        related: "def verify(plain, stored):\n    return bcrypt.checkpw(plain.encode(), stored)",
        unrelated: "def average(values):\n    return sum(values) / len(values)",
    },
    Case {
        query: "how do I log in with OAuth",
        related: "Send the user to the provider's consent page. The provider sends back a code. Swap the code for an access token.",
        unrelated: "Bake the bread at 220 degrees for 35 minutes, then let it cool on a rack.",
    },
    Case {
        query: "remove old rows from the database",
        related: "DELETE FROM events WHERE created_at < datetime('now', '-30 days');",
        unrelated: ".button { border-radius: 6px; padding: 4px 12px; }",
    },
    Case {
        query: "onde se validam os endereços de email",
        related: "func isValidEmail(address string) bool {\n\t_, err := mail.ParseAddress(address)\n\treturn err == nil\n}",
        unrelated: "func fibonacci(n int) int {\n\tif n < 2 {\n\t\treturn n\n\t}\n\treturn fibonacci(n-1) + fibonacci(n-2)\n}",
    },
];

pub fn run(model: &ModelArgs, folder: &Path, sample: usize) -> Result<Value> {
    let mut embedder = Embedder::load(model)?;
    let card = card_scores(&mut embedder)?;
    let cases = case_scores(&mut embedder)?;
    let repo = repo::read(folder)?;
    let sample = repo::sample(&repo.chunks, sample)
        .into_iter()
        .map(|chunk| embedder.document_tokens(&chunk.text))
        .collect::<Result<Vec<Tokens>>>()?;
    let vectors = embed_each(&mut embedder, &sample)?;
    let batched = match model.fixed_shape {
        Some(_) => None,
        None => Some(agreement(
            &vectors,
            &embed_together(&mut embedder, &sample)?,
        )),
    };
    drop(embedder);
    let mut reference = Embedder::load(&ModelArgs {
        quantization: Quantization::Fp32,
        provider: Provider::Cpu,
        fixed_shape: None,
        ..model.clone()
    })?;
    let expected = embed_each(&mut reference, &sample)?;
    Ok(json!({
        "quantization": format!("{:?}", model.quantization),
        "provider": format!("{:?}", model.provider),
        "last_token": sample[0].last(),
        "model_card": card,
        "related_above_unrelated": cases,
        "one_at_a_time_against_batches_of_4": batched,
        "against_fp32_on_the_cpu": agreement(&vectors, &expected),
    }))
}

fn card_scores(embedder: &mut Embedder) -> Result<Value> {
    let documents = CARD_DOCUMENTS
        .iter()
        .map(|document| embedder.embed_document(document))
        .collect::<Result<Vec<_>>>()?;
    let mut scores = Vec::new();
    let mut largest_gap = 0.0_f32;
    for (query, expected) in CARD_QUERIES.iter().zip(CARD_SCORES) {
        let query = embedder.embed_query(query)?;
        for (document, expected) in documents.iter().zip(expected) {
            let score = dot(&query, document);
            largest_gap = largest_gap.max((score - expected).abs());
            scores.push(score);
        }
    }
    Ok(json!({ "scores": scores, "expected": CARD_SCORES, "largest_gap": largest_gap }))
}

fn case_scores(embedder: &mut Embedder) -> Result<Value> {
    let scores = CASES
        .iter()
        .map(|case| {
            let query = embedder.embed_query(case.query)?;
            let related = dot(&query, &embedder.embed_document(case.related)?);
            let unrelated = dot(&query, &embedder.embed_document(case.unrelated)?);
            Ok((case.query, related, unrelated))
        })
        .collect::<Result<Vec<_>>>()?;
    let passed = scores
        .iter()
        .filter(|(_, related, unrelated)| related > unrelated)
        .count();
    Ok(json!({ "passed": passed, "of": CASES.len(), "scores": scores }))
}

fn embed_each(embedder: &mut Embedder, sample: &[Tokens]) -> Result<Vec<Vec<f32>>> {
    let mut vectors = Vec::new();
    for text in sample {
        vectors.extend(embedder.embed(&[text])?);
    }
    Ok(vectors)
}

fn embed_together(embedder: &mut Embedder, sample: &[Tokens]) -> Result<Vec<Vec<f32>>> {
    let mut vectors = Vec::new();
    for texts in sample.chunks(4) {
        vectors.extend(embedder.embed(&texts.iter().collect::<Vec<&Tokens>>())?);
    }
    Ok(vectors)
}

fn agreement(vectors: &[Vec<f32>], expected: &[Vec<f32>]) -> Value {
    let cosines: Vec<f32> = vectors
        .iter()
        .zip(expected)
        .map(|(left, right)| dot(left, right))
        .collect();
    let same_neighbor = (0..vectors.len())
        .filter(|index| nearest(vectors, *index) == nearest(expected, *index))
        .count();
    json!({
        "mean_cosine": cosines.iter().sum::<f32>() / cosines.len() as f32,
        "lowest_cosine": cosines.iter().copied().fold(1.0, f32::min),
        "same_nearest_neighbor": same_neighbor,
        "of": vectors.len(),
    })
}

fn nearest(vectors: &[Vec<f32>], index: usize) -> Option<usize> {
    (0..vectors.len())
        .filter(|other| *other != index)
        .max_by(|left, right| {
            dot(&vectors[index], &vectors[*left]).total_cmp(&dot(&vectors[index], &vectors[*right]))
        })
}
