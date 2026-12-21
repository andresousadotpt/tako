use std::path::Path;
use std::sync::OnceLock;

use anyhow::{Result, anyhow};
use clap::ValueEnum;
use ort::environment::Environment;
use ort::ep::coreml::{ComputeUnits, ModelFormat};
use ort::ep::{CPU, CoreML, ExecutionProviderDispatch};
use ort::logging::{LogLevel, LoggerFunction};
use ort::session::Session;
use ort::session::builder::{AutoDevicePolicy, SessionBuilder};

use crate::args::ModelArgs;

static ENVIRONMENT: OnceLock<Environment> = OnceLock::new();

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Quantization {
    Fp32,
    Fp16,
    Int8,
    Uint8,
    Q4,
    Q4f16,
}

impl Quantization {
    fn file(self) -> &'static str {
        match self {
            Quantization::Fp32 => "onnx/model.onnx",
            Quantization::Fp16 => "onnx/model_fp16.onnx",
            Quantization::Int8 => "onnx/model_int8.onnx",
            Quantization::Uint8 => "onnx/model_uint8.onnx",
            Quantization::Q4 => "onnx/model_q4.onnx",
            Quantization::Q4f16 => "onnx/model_q4f16.onnx",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Provider {
    Cpu,
    CoremlAll,
    CoremlGpu,
    CoremlNeuralEngine,
}

impl Provider {
    fn compute_units(self) -> Option<ComputeUnits> {
        match self {
            Provider::Cpu => None,
            Provider::CoremlAll => Some(ComputeUnits::All),
            Provider::CoremlGpu => Some(ComputeUnits::CPUAndGPU),
            Provider::CoremlNeuralEngine => Some(ComputeUnits::CPUAndNeuralEngine),
        }
    }
}

pub fn load(model: &ModelArgs) -> Result<Session> {
    open(model, None)
}

pub fn load_with_log(model: &ModelArgs, logger: LoggerFunction) -> Result<Session> {
    open(model, Some(logger))
}

fn open(model: &ModelArgs, logger: Option<LoggerFunction>) -> Result<Session> {
    let mut builder = Session::builder(environment()?)?
        .with_auto_device(AutoDevicePolicy::PreferCPU)
        .map_err(recovered)?
        .with_execution_providers(providers(model))
        .map_err(recovered)?;
    builder = fix_sizes(builder, [("past_sequence_length", 0)])?;
    if let Some(threads) = model.threads {
        builder = builder.with_intra_threads(threads).map_err(recovered)?;
    }
    if let Some(shape) = model.fixed_shape {
        builder = fix_sizes(
            builder,
            [
                ("batch_size", shape.batch),
                ("sequence_length", shape.tokens),
                ("total_sequence_length", shape.tokens),
            ],
        )?;
    }
    if let Some(logger) = logger {
        builder = builder
            .with_logger(logger)
            .map_err(recovered)?
            .with_log_level(LogLevel::Verbose)
            .map_err(recovered)?;
    }
    Ok(builder.commit_from_file(model.model_folder.join(model.quantization.file()))?)
}

fn environment() -> Result<&'static Environment> {
    if let Some(environment) = ENVIRONMENT.get() {
        return Ok(environment);
    }
    let environment = ort::init().with_telemetry(false).build()?;
    Ok(ENVIRONMENT.get_or_init(|| environment))
}

fn fix_sizes(
    builder: SessionBuilder,
    sizes: impl IntoIterator<Item = (&'static str, usize)>,
) -> Result<SessionBuilder> {
    sizes
        .into_iter()
        .try_fold(builder, |builder, (name, size)| {
            builder
                .with_dimension_override(name, i64::try_from(size)?)
                .map_err(recovered)
        })
}

fn providers(model: &ModelArgs) -> Vec<ExecutionProviderDispatch> {
    let cpu = CPU::default().build();
    match model.provider.compute_units() {
        None => vec![cpu],
        Some(units) => vec![coreml(units, model.coreml_cache.as_deref()), cpu],
    }
}

fn coreml(units: ComputeUnits, cache: Option<&Path>) -> ExecutionProviderDispatch {
    let provider = CoreML::default()
        .with_model_format(ModelFormat::MLProgram)
        .with_compute_units(units);
    match cache {
        Some(folder) => provider.with_model_cache_dir(folder.display()),
        None => provider,
    }
    .build()
    .error_on_failure()
}

fn recovered(error: ort::Error<SessionBuilder>) -> anyhow::Error {
    anyhow!("{error}")
}
