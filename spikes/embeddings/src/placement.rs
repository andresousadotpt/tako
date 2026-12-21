use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use anyhow::Result;
use serde_json::{Value, json};

use crate::args::ModelArgs;
use crate::model;

pub fn run(model: &ModelArgs) -> Result<Value> {
    let lines = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&lines);
    let session = model::load_with_log(
        model,
        Arc::new(move |_, _, _, _, message| {
            if let Ok(mut lines) = sink.lock() {
                lines.push(message.to_string());
            }
        }),
    );
    let lines = lines.lock().map(|lines| lines.clone()).unwrap_or_default();
    Ok(json!({
        "quantization": format!("{:?}", model.quantization),
        "provider": format!("{:?}", model.provider),
        "fixed_shape": model.fixed_shape.map(|shape| format!("{}x{}", shape.batch, shape.tokens)),
        "loaded": session.map_or_else(|error| error.to_string(), |_| "yes".to_string()),
        "coreml_summary": lines.iter().filter(|line| line.contains("number of partitions")).collect::<Vec<_>>(),
        "providers": lines.iter().filter(|line| line.contains("placed on")).collect::<Vec<_>>(),
        "operators": operators(&lines),
    }))
}

fn operators(lines: &[String]) -> BTreeMap<String, usize> {
    let mut counts = BTreeMap::new();
    for line in lines {
        let Some((operator, rest)) = line.trim().split_once(" (") else {
            continue;
        };
        if rest.ends_with(')') && operator.chars().all(char::is_alphanumeric) {
            *counts.entry(operator.to_string()).or_default() += 1;
        }
    }
    counts
}
