use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
use serde_json::{Map, Value};
use tako_protocol::mcp_server::RELAY_HEADERS_VARIABLE;

use super::RelayError;

pub fn from_json(text: Option<&str>) -> Result<HeaderMap, RelayError> {
    let Some(text) = text.filter(|text| !text.trim().is_empty()) else {
        return Ok(HeaderMap::new());
    };
    let object: Map<String, Value> = serde_json::from_str(text).map_err(|_| not_an_object())?;
    object
        .iter()
        .map(|(name, value)| header(name, value))
        .collect()
}

fn header(name: &str, value: &Value) -> Result<(HeaderName, HeaderValue), RelayError> {
    let value = value.as_str().ok_or_else(not_an_object)?;
    let bad = || {
        RelayError(format!(
            "{RELAY_HEADERS_VARIABLE} has a bad header: {name}."
        ))
    };
    let name = HeaderName::from_bytes(name.as_bytes()).map_err(|_| bad())?;
    let mut value = HeaderValue::from_str(value).map_err(|_| bad())?;
    value.set_sensitive(true);
    Ok((name, value))
}

fn not_an_object() -> RelayError {
    RelayError(format!(
        "{RELAY_HEADERS_VARIABLE} must be a JSON object of strings."
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_variable_means_no_headers() {
        assert!(from_json(None).unwrap().is_empty());
        assert!(from_json(Some("")).unwrap().is_empty());
    }

    #[test]
    fn reads_an_object_of_strings() {
        let headers = from_json(Some(r#"{"Authorization":"Bearer tok","X-Team":"api"}"#)).unwrap();
        assert_eq!(headers["authorization"], "Bearer tok");
        assert_eq!(headers["x-team"], "api");
        assert!(headers["authorization"].is_sensitive());
    }

    #[test]
    fn refuses_anything_else_without_showing_a_value() {
        let not_strings = from_json(Some(r#"{"Authorization":1}"#)).unwrap_err();
        assert_eq!(
            not_strings.0,
            "TAKO_MCP_HEADERS must be a JSON object of strings."
        );
        let bad_value = from_json(Some(r#"{"Authorization":"secret\nvalue"}"#)).unwrap_err();
        assert_eq!(
            bad_value.0,
            "TAKO_MCP_HEADERS has a bad header: Authorization."
        );
        assert!(from_json(Some("[]")).is_err());
    }
}
