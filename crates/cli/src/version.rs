use tako_protocol::{PROTOCOL, VERSION};

use crate::Cli;
use crate::connect::{connect_if_running, hello_even_on_mismatch};
use crate::failure::Failure;

pub fn print_versions(cli: &mut Cli) -> Result<(), Failure> {
    writeln!(cli.output, "tako {VERSION} (protocol {PROTOCOL})")?;
    let line = takod_line(cli)?;
    writeln!(cli.output, "{line}")?;
    Ok(())
}

fn takod_line(cli: &Cli) -> Result<String, Failure> {
    let Some(client) = connect_if_running(cli)? else {
        return Ok("takod isn't running".to_string());
    };
    let takod = hello_even_on_mismatch(&client)?;
    Ok(format!(
        "takod {} (protocol {})",
        takod.version, takod.protocol
    ))
}
