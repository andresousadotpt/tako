use std::env;
use std::path::{Path, PathBuf};

use ort::environment::Environment;
use ort::session::Session;
use ort::session::builder::{AutoDevicePolicy, SessionBuilder};

use crate::Failure;

const LIBRARY: &str = "libonnxruntime.1.31.1.dylib";
const FRAMEWORKS: &str = "../Frameworks";
const THREADS: usize = 2;

pub fn load(model: &Path) -> Result<Session, Failure> {
    let environment = environment()?;
    let mut builder = Session::builder(environment)?
        .with_auto_device(AutoDevicePolicy::PreferCPU)
        .map_err(failure)?
        .with_intra_threads(THREADS)
        .map_err(failure)?
        .with_dimension_override("past_sequence_length", 0)
        .map_err(failure)?;
    Ok(builder.commit_from_file(model)?)
}

fn environment() -> Result<&'static Environment, Failure> {
    let environment = ort::init_from(library()?)?.with_telemetry(false).build()?;
    Ok(Box::leak(Box::new(environment)))
}

fn library() -> Result<PathBuf, Failure> {
    let program = env::current_exe()?;
    let in_the_app = program
        .parent()
        .map(|folder| folder.join(FRAMEWORKS).join(LIBRARY));
    in_the_app
        .into_iter()
        .chain(built_here())
        .find(|library| library.is_file())
        .ok_or_else(|| format!("{LIBRARY} is missing.").into())
}

#[cfg(debug_assertions)]
fn built_here() -> Option<PathBuf> {
    Some(PathBuf::from(env!("TAKO_BUILT_ENGINE")))
}

#[cfg(not(debug_assertions))]
fn built_here() -> Option<PathBuf> {
    None
}

fn failure(error: ort::Error<SessionBuilder>) -> Failure {
    error.to_string().into()
}
