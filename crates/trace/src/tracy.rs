#[cfg(all(feature = "tracy", not(debug_assertions)))]
compile_error!("The tracy feature is for dev builds only.");

#[cfg(feature = "tracy")]
pub fn layer() -> Option<tracing_tracy::TracyLayer> {
    Some(tracing_tracy::TracyLayer::default())
}

#[cfg(not(feature = "tracy"))]
pub fn layer() -> Option<tracing_subscriber::layer::Identity> {
    None
}
