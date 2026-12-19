use tako_protocol::PROTOCOL;

fn main() {
    println!("tako {} (protocol {PROTOCOL})", env!("CARGO_PKG_VERSION"));
}
