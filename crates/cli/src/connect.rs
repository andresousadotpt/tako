use std::io;

use tako_protocol::start::means_not_running;
use tako_protocol::types::{ClientKind, MismatchData};
use tako_protocol::{CallError, Client, PROTOCOL, RpcError, StartError, Takod, code, home};

use crate::Cli;
use crate::failure::Failure;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TakodVersion {
    pub version: String,
    pub protocol: u32,
}

pub fn connect(cli: &Cli) -> Result<Client, Failure> {
    match cli.launcher {
        Some(launcher) => tako_protocol::connect_or_start(&home::socket_path(&cli.home), launcher)
            .map_err(|error| start_failure(cli, error)),
        None => connect_if_running(cli)?.ok_or_else(|| not_running(cli)),
    }
}

pub fn connect_if_running(cli: &Cli) -> Result<Option<Client>, Failure> {
    match Client::connect(&home::socket_path(&cli.home)) {
        Ok(client) => Ok(Some(client)),
        Err(error) if means_not_running(&error) => Ok(None),
        Err(error) => Err(connect_failure(&error)),
    }
}

pub fn say_hello(takod: &dyn Takod) -> Result<TakodVersion, Failure> {
    let takod_version = hello_even_on_mismatch(takod)?;
    if takod_version.protocol == PROTOCOL {
        Ok(takod_version)
    } else {
        Err(Failure::mismatch(takod_version.protocol))
    }
}

pub fn hello_even_on_mismatch(takod: &dyn Takod) -> Result<TakodVersion, CallError> {
    match takod.hello(ClientKind::Cli) {
        Ok(hello) => Ok(TakodVersion {
            version: hello.version,
            protocol: hello.protocol,
        }),
        Err(CallError::Rpc(error)) => version_from_mismatch(&error).ok_or(CallError::Rpc(error)),
        Err(error) => Err(error),
    }
}

fn version_from_mismatch(error: &RpcError) -> Option<TakodVersion> {
    if error.code != code::PROTOCOL_MISMATCH {
        return None;
    }
    let data: MismatchData = error.data_as()?;
    Some(TakodVersion {
        version: data.takod_version,
        protocol: data.takod_protocol,
    })
}

fn start_failure(cli: &Cli, error: StartError) -> Failure {
    match (&error, &cli.logs_folder) {
        (StartError::TimedOut(_), Some(logs)) => {
            Failure::new(format!("{error} Read its log in {}.", logs.display()))
        }
        _ => Failure::new(error.to_string()),
    }
}

fn connect_failure(error: &io::Error) -> Failure {
    Failure::new(format!("Can't connect to takod: {error}."))
}

fn not_running(cli: &Cli) -> Failure {
    Failure::new(format!(
        "takod isn't running in {}. tako starts takod only on macOS, with TAKO_HOME unset. Start takod yourself with the same TAKO_HOME.",
        cli.home.display()
    ))
}
