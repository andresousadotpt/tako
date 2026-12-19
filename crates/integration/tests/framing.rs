use serde_json::{Value, json};
use tako_integration::TestTakod;
use tako_protocol::code;
use tako_protocol::frame::MAX_LINE_BYTES;

fn error_code(reply: Option<Value>) -> i64 {
    reply.expect("takod sent no reply")["error"]["code"]
        .as_i64()
        .expect("the reply has no error code")
}

#[test]
fn bad_json_gets_a_parse_error_and_the_connection_stays_open() {
    let takod = TestTakod::start();
    let mut raw = takod.connect_raw();
    raw.send_line(b"{not json");
    let reply = raw.read_json();
    assert_eq!(reply.as_ref().unwrap()["id"], Value::Null);
    assert_eq!(error_code(reply), i64::from(code::PARSE_ERROR));

    raw.send_line(br#"{"jsonrpc":"2.0","id":1,"method":"takod.ping"}"#);
    assert_eq!(error_code(raw.read_json()), i64::from(code::HELLO_FIRST));
}

#[test]
fn a_batch_gets_an_invalid_request() {
    let takod = TestTakod::start();
    let mut raw = takod.connect_raw();
    raw.send_line(br#"[{"jsonrpc":"2.0","id":1,"method":"takod.ping"}]"#);
    assert_eq!(
        error_code(raw.read_json()),
        i64::from(code::INVALID_REQUEST)
    );
}

#[test]
fn an_unknown_method_gets_method_not_found() {
    let takod = TestTakod::start();
    let mut raw = takod.connect_raw();
    let hello = json!({"jsonrpc": "2.0", "id": 1, "method": "takod.hello",
        "params": {"protocol": tako_protocol::PROTOCOL, "client": "test", "version": "0"}});
    raw.send_line(hello.to_string().as_bytes());
    assert_eq!(
        raw.read_json().unwrap()["result"]["protocol"],
        json!(tako_protocol::PROTOCOL)
    );
    raw.send_line(br#"{"jsonrpc":"2.0","id":2,"method":"session.close"}"#);
    let reply = raw.read_json();
    assert_eq!(reply.as_ref().unwrap()["id"], json!(2));
    assert_eq!(error_code(reply), i64::from(code::METHOD_NOT_FOUND));
}

#[test]
fn a_line_over_the_limit_gets_an_invalid_request_and_a_close() {
    let takod = TestTakod::start();
    let mut raw = takod.connect_raw();
    raw.send_line(&vec![b'a'; MAX_LINE_BYTES + 1]);
    assert_eq!(
        error_code(raw.read_json()),
        i64::from(code::INVALID_REQUEST)
    );
    assert_eq!(raw.read_json(), None);
}
