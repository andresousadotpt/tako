use tako_crash::Program;
use tako_protocol::PROTOCOL;
use tako_trace::Output;

fn main() {
    let _trace = tako_trace::init("tako", Output::Stderr);
    tako_crash::install(Program::Cli);
    tako_crash::panic_if_asked();
    println!("tako {} (protocol {PROTOCOL})", env!("CARGO_PKG_VERSION"));
}
