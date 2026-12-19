use tako_protocol::PROTOCOL_VERSION;

fn main() {
    println!(
        "takod {} (protocol {PROTOCOL_VERSION})",
        env!("CARGO_PKG_VERSION")
    );
}
