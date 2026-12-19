use serde::de::{self, Deserializer};
use serde::ser::Serializer;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::error::RpcError;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct JsonRpc;

impl JsonRpc {
    pub const VERSION: &'static str = "2.0";
}

impl Serialize for JsonRpc {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(JsonRpc::VERSION)
    }
}

impl<'de> Deserialize<'de> for JsonRpc {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<JsonRpc, D::Error> {
        let version = String::deserialize(deserializer)?;
        if version == JsonRpc::VERSION {
            Ok(JsonRpc)
        } else {
            Err(de::Error::custom("jsonrpc must be \"2.0\""))
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Request {
    pub jsonrpc: JsonRpc,
    pub id: u64,
    pub method: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub params: Option<Value>,
}

impl Request {
    pub fn new(id: u64, method: &str, params: Option<Value>) -> Request {
        Request {
            jsonrpc: JsonRpc,
            id,
            method: method.to_string(),
            params,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Notification {
    pub jsonrpc: JsonRpc,
    pub method: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub params: Option<Value>,
}

impl Notification {
    pub fn new(method: &str, params: Option<Value>) -> Notification {
        Notification {
            jsonrpc: JsonRpc,
            method: method.to_string(),
            params,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Outcome {
    #[serde(rename = "result")]
    Success(Value),
    #[serde(rename = "error")]
    Failure(RpcError),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Response {
    pub jsonrpc: JsonRpc,
    pub id: Option<u64>,
    #[serde(flatten)]
    pub outcome: Outcome,
}

impl Response {
    pub fn success(id: u64, result: Value) -> Response {
        Response {
            jsonrpc: JsonRpc,
            id: Some(id),
            outcome: Outcome::Success(result),
        }
    }

    pub fn failure(id: Option<u64>, error: RpcError) -> Response {
        Response {
            jsonrpc: JsonRpc,
            id,
            outcome: Outcome::Failure(error),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Message {
    Request(Request),
    Notification(Notification),
    Response(Response),
}

impl Message {
    pub fn parse(line: &[u8]) -> Result<Message, RpcError> {
        let value: Value = serde_json::from_slice(line).map_err(|_| RpcError::parse_error())?;
        match value {
            Value::Object(fields) => Message::from_fields(fields),
            Value::Array(_) => Err(RpcError::invalid_request("takod doesn't take batches.")),
            _ => Err(RpcError::invalid_request(
                "A message must be a JSON object.",
            )),
        }
    }

    fn from_fields(fields: Map<String, Value>) -> Result<Message, RpcError> {
        let has_method = fields.contains_key("method");
        let has_id = fields.contains_key("id");
        let value = Value::Object(fields);
        let message = match (has_method, has_id) {
            (true, true) => serde_json::from_value(value).map(Message::Request),
            (true, false) => serde_json::from_value(value).map(Message::Notification),
            (false, true) => serde_json::from_value(value).map(Message::Response),
            (false, false) => {
                return Err(RpcError::invalid_request(
                    "A message needs a method or an id.",
                ));
            }
        };
        message.map_err(|error| {
            RpcError::invalid_request(format!("Not a JSON-RPC 2.0 message: {error}."))
        })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::code;

    fn parse_error_code(line: &str) -> i32 {
        Message::parse(line.as_bytes()).unwrap_err().code
    }

    #[test]
    fn parses_a_request() {
        let message = Message::parse(br#"{"jsonrpc":"2.0","id":7,"method":"takod.ping"}"#).unwrap();
        assert_eq!(
            message,
            Message::Request(Request::new(7, "takod.ping", None))
        );
    }

    #[test]
    fn parses_a_notification() {
        let line = br#"{"jsonrpc":"2.0","method":"takod.stopping","params":{"reason":"idle"}}"#;
        let message = Message::parse(line).unwrap();
        let expected = Notification::new("takod.stopping", Some(json!({"reason": "idle"})));
        assert_eq!(message, Message::Notification(expected));
    }

    #[test]
    fn parses_a_result_and_an_error() {
        let result = Message::parse(br#"{"jsonrpc":"2.0","id":1,"result":{}}"#).unwrap();
        assert_eq!(result, Message::Response(Response::success(1, json!({}))));
        let error =
            Message::parse(br#"{"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":"x"}}"#)
                .unwrap();
        let expected = Response::failure(None, RpcError::new(code::PARSE_ERROR, "x"));
        assert_eq!(error, Message::Response(expected));
    }

    #[test]
    fn bad_json_is_a_parse_error() {
        assert_eq!(parse_error_code("{not json"), code::PARSE_ERROR);
        assert_eq!(parse_error_code(""), code::PARSE_ERROR);
    }

    #[test]
    fn a_batch_is_an_invalid_request() {
        let batch = r#"[{"jsonrpc":"2.0","id":1,"method":"takod.ping"}]"#;
        assert_eq!(parse_error_code(batch), code::INVALID_REQUEST);
    }

    #[test]
    fn other_shapes_are_invalid_requests() {
        let cases = [
            r#""takod.ping""#,
            r#"{"jsonrpc":"2.0"}"#,
            r#"{"jsonrpc":"1.0","id":1,"method":"takod.ping"}"#,
            r#"{"id":1,"method":"takod.ping"}"#,
            r#"{"jsonrpc":"2.0","id":1.5,"method":"takod.ping"}"#,
            r#"{"jsonrpc":"2.0","id":"a","method":"takod.ping"}"#,
            r#"{"jsonrpc":"2.0","id":1,"method":7}"#,
        ];
        for case in cases {
            assert_eq!(parse_error_code(case), code::INVALID_REQUEST, "{case}");
        }
    }

    #[test]
    fn a_response_with_no_id_is_written_with_a_null_id() {
        let response = Response::failure(None, RpcError::parse_error());
        let line = serde_json::to_string(&response).unwrap();
        assert!(
            line.starts_with(r#"{"jsonrpc":"2.0","id":null,"error":"#),
            "{line}"
        );
    }
}
