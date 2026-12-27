use std::borrow::Cow;
use std::path::Path;

use ort::memory::Allocator;
use ort::session::{Session, SessionInputValue};
use ort::value::Tensor;
use tokenizers::{Tokenizer, TruncationParams};

use crate::vector::in_whole_numbers;
use crate::{Failure, engine};

const MOST_TOKENS: usize = 1024;
const KEY_VALUE_HEADS: usize = 8;
const HEAD_SIZE: usize = 128;
const QUERY_PROMPT: &str =
    "Instruct: Given a web search query, retrieve relevant passages that answer the query\nQuery:";

pub struct Embedder {
    session: Session,
    tokenizer: Tokenizer,
    past: Vec<String>,
}

impl Embedder {
    pub fn load(model: &Path, tokenizer: &Path) -> Result<Embedder, Failure> {
        let mut tokenizer = Tokenizer::from_file(tokenizer)?;
        tokenizer.with_truncation(Some(TruncationParams {
            max_length: MOST_TOKENS,
            ..TruncationParams::default()
        }))?;
        let session = engine::load(model)?;
        let past = session
            .inputs()
            .iter()
            .map(|input| input.name().to_string())
            .filter(|name| name.starts_with("past_key_values"))
            .collect();
        Ok(Embedder {
            session,
            tokenizer,
            past,
        })
    }

    pub fn query(&mut self, text: &str) -> Result<Vec<i8>, Failure> {
        self.document(&format!("{QUERY_PROMPT}{text}"))
    }

    pub fn document(&mut self, text: &str) -> Result<Vec<i8>, Failure> {
        let encoding = self.tokenizer.encode(text, true)?;
        let tokens: Vec<i64> = encoding.get_ids().iter().copied().map(i64::from).collect();
        let last = tokens.len().checked_sub(1).ok_or("the text is empty")?;
        let inputs = self.inputs(tokens)?;
        let outputs = self.session.run(inputs)?;
        let (shape, hidden) = outputs["last_hidden_state"].try_extract_tensor::<f32>()?;
        let size = usize::try_from(shape[2])?;
        Ok(in_whole_numbers(&hidden[last * size..][..size]))
    }

    fn inputs(
        &self,
        tokens: Vec<i64>,
    ) -> Result<Vec<(Cow<'static, str>, SessionInputValue<'static>)>, Failure> {
        let shape = [1, tokens.len()];
        let mask = vec![1_i64; tokens.len()];
        let positions: Vec<i64> = (0..i64::try_from(tokens.len())?).collect();
        let mut inputs: Vec<(Cow<'static, str>, SessionInputValue<'static>)> = vec![
            (
                "input_ids".into(),
                Tensor::from_array((shape, tokens))?.into(),
            ),
            (
                "attention_mask".into(),
                Tensor::from_array((shape, mask))?.into(),
            ),
            (
                "position_ids".into(),
                Tensor::from_array((shape, positions))?.into(),
            ),
        ];
        let allocator = Allocator::default();
        for name in &self.past {
            let empty = Tensor::<f32>::new(&allocator, [1, KEY_VALUE_HEADS, 0, HEAD_SIZE])?;
            inputs.push((name.clone().into(), empty.into()));
        }
        Ok(inputs)
    }
}
