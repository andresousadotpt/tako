use std::borrow::Cow;

use anyhow::{Result, anyhow, ensure};
use half::f16;
use ort::memory::Allocator;
use ort::session::{Session, SessionInputValue};
use ort::value::{Tensor, TensorElementType, ValueType};
use tokenizers::{Tokenizer, TruncationParams};

use crate::args::{FixedShape, ModelArgs};
use crate::model;

const PAD_TOKEN: i64 = 151_643;
const KEY_VALUE_HEADS: usize = 8;
const HEAD_SIZE: usize = 128;
const QUERY_PROMPT: &str =
    "Instruct: Given a web search query, retrieve relevant passages that answer the query\nQuery:";

pub type Tokens = Vec<i64>;
pub type Vector = Vec<f32>;

pub struct Embedder {
    session: Session,
    tokenizer: Tokenizer,
    past: Vec<(String, TensorElementType)>,
    fixed_shape: Option<FixedShape>,
}

impl Embedder {
    pub fn load(model: &ModelArgs) -> Result<Embedder> {
        Ok(Embedder::new(
            model::load(model)?,
            load_tokenizer(model)?,
            model.fixed_shape,
        ))
    }

    fn new(session: Session, tokenizer: Tokenizer, fixed_shape: Option<FixedShape>) -> Embedder {
        let past = session
            .inputs()
            .iter()
            .filter_map(|input| match input.dtype() {
                ValueType::Tensor { ty, .. } if input.name().starts_with("past_key_values") => {
                    Some((input.name().to_string(), *ty))
                }
                _ => None,
            })
            .collect();
        Embedder {
            session,
            tokenizer,
            past,
            fixed_shape,
        }
    }

    pub fn document_tokens(&self, text: &str) -> Result<Tokens> {
        tokens(&self.tokenizer, text)
    }

    pub fn query_tokens(&self, query: &str) -> Result<Tokens> {
        self.document_tokens(&format!("{QUERY_PROMPT}{query}"))
    }

    pub fn embed_document(&mut self, text: &str) -> Result<Vector> {
        let tokens = self.document_tokens(text)?;
        self.embed_one(&tokens)
    }

    pub fn embed_query(&mut self, query: &str) -> Result<Vector> {
        let tokens = self.query_tokens(query)?;
        self.embed_one(&tokens)
    }

    fn embed_one(&mut self, tokens: &Tokens) -> Result<Vector> {
        self.embed(&[tokens])?
            .pop()
            .ok_or_else(|| anyhow!("the model returned no vector"))
    }

    pub fn embed(&mut self, texts: &[&Tokens]) -> Result<Vec<Vector>> {
        let longest = texts.iter().map(|text| text.len()).max().unwrap_or(1);
        let (rows, width) = self
            .fixed_shape
            .map_or((texts.len(), longest), |shape| (shape.batch, shape.tokens));
        ensure!(
            texts.len() <= rows && longest <= width,
            "{} texts of up to {longest} tokens do not fit in {rows}x{width}",
            texts.len()
        );
        let inputs = self.inputs(texts, rows, width)?;
        let outputs = self.session.run(inputs)?;
        let (shape, hidden) = outputs["last_hidden_state"].try_extract_tensor::<f32>()?;
        let size = usize::try_from(shape[2])?;
        Ok(texts
            .iter()
            .enumerate()
            .map(|(row, text)| {
                let start = (row * width + text.len() - 1) * size;
                normalized(&hidden[start..start + size])
            })
            .collect())
    }

    fn inputs(
        &self,
        texts: &[&Tokens],
        rows: usize,
        width: usize,
    ) -> Result<Vec<(Cow<'static, str>, SessionInputValue<'static>)>> {
        let shape = [rows, width];
        let mut ids = vec![PAD_TOKEN; rows * width];
        let mut mask = vec![0_i64; rows * width];
        for row in 0..rows {
            let start = row * width;
            let text = texts.get(row).map_or(&[PAD_TOKEN][..], |text| text);
            ids[start..start + text.len()].copy_from_slice(text);
            mask[start..start + text.len()].fill(1);
        }
        let last_position = i64::try_from(width)?;
        let positions: Vec<i64> = (0..rows).flat_map(|_| 0..last_position).collect();
        let mut inputs: Vec<(Cow<'static, str>, SessionInputValue<'static>)> = vec![
            ("input_ids".into(), Tensor::from_array((shape, ids))?.into()),
            (
                "attention_mask".into(),
                Tensor::from_array((shape, mask))?.into(),
            ),
            (
                "position_ids".into(),
                Tensor::from_array((shape, positions))?.into(),
            ),
        ];
        for (name, element) in &self.past {
            inputs.push((name.clone().into(), empty_past(*element, rows)?));
        }
        Ok(inputs)
    }
}

pub fn load_tokenizer(model: &ModelArgs) -> Result<Tokenizer> {
    let mut tokenizer = Tokenizer::from_file(model.model_folder.join("tokenizer.json"))
        .map_err(|error| anyhow!("{error}"))?;
    let max_length = model
        .fixed_shape
        .map_or(model.max_tokens, |shape| shape.tokens.min(model.max_tokens));
    tokenizer
        .with_truncation(Some(TruncationParams {
            max_length,
            ..TruncationParams::default()
        }))
        .map_err(|error| anyhow!("{error}"))?;
    Ok(tokenizer)
}

pub fn tokens(tokenizer: &Tokenizer, text: &str) -> Result<Tokens> {
    let encoding = tokenizer
        .encode(text, true)
        .map_err(|error| anyhow!("{error}"))?;
    Ok(encoding.get_ids().iter().copied().map(i64::from).collect())
}

fn empty_past(element: TensorElementType, rows: usize) -> Result<SessionInputValue<'static>> {
    let shape = [rows, KEY_VALUE_HEADS, 0, HEAD_SIZE];
    let allocator = Allocator::default();
    Ok(match element {
        TensorElementType::Float16 => Tensor::<f16>::new(&allocator, shape)?.into(),
        _ => Tensor::<f32>::new(&allocator, shape)?.into(),
    })
}

fn normalized(vector: &[f32]) -> Vector {
    let length = dot(vector, vector).sqrt();
    vector.iter().map(|value| value / length).collect()
}

pub fn dot(left: &[f32], right: &[f32]) -> f32 {
    left.iter().zip(right).map(|(a, b)| a * b).sum()
}
