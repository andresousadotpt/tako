use std::path::PathBuf;

use clap::{Parser, Subcommand};

use crate::model::{Provider, Quantization};

#[derive(Parser)]
pub struct Args {
    #[command(flatten)]
    pub model: ModelArgs,
    #[arg(long)]
    pub report: Option<PathBuf>,
    #[command(subcommand)]
    pub command: Command,
}

#[derive(clap::Args, Clone)]
pub struct ModelArgs {
    #[arg(long)]
    pub model_folder: PathBuf,
    #[arg(long, default_value = "int8")]
    pub quantization: Quantization,
    #[arg(long, default_value = "cpu")]
    pub provider: Provider,
    #[arg(long)]
    pub coreml_cache: Option<PathBuf>,
    #[arg(long, value_parser = parse_shape)]
    pub fixed_shape: Option<FixedShape>,
    #[arg(long, default_value_t = 1024)]
    pub max_tokens: usize,
    #[arg(long)]
    pub threads: Option<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FixedShape {
    pub batch: usize,
    pub tokens: usize,
}

#[derive(Subcommand)]
pub enum Command {
    Chunks {
        repo: PathBuf,
    },
    Bench(BenchOptions),
    Check {
        repo: PathBuf,
        #[arg(long, default_value_t = 32)]
        sample: usize,
    },
    Index {
        repo: PathBuf,
        #[arg(long, default_value_t = 1)]
        batch: usize,
    },
    Placement,
}

#[derive(clap::Args)]
pub struct BenchOptions {
    pub repo: PathBuf,
    #[arg(long, default_value_t = 64)]
    pub sample: usize,
    #[arg(long, value_delimiter = ',', default_value = "1")]
    pub batches: Vec<usize>,
    #[arg(long, default_value_t = 3)]
    pub runs: usize,
    #[arg(long, default_value_t = 30)]
    pub queries: usize,
}

fn parse_shape(text: &str) -> Result<FixedShape, String> {
    let (batch, tokens) = text.split_once('x').ok_or("write it as BATCHxTOKENS")?;
    let number = |part: &str| part.parse::<usize>().map_err(|error| error.to_string());
    Ok(FixedShape {
        batch: number(batch)?,
        tokens: number(tokens)?,
    })
}
