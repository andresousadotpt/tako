use std::sync::Arc;

use http::header::{AUTHORIZATION, HOST, ORIGIN};
use http::{HeaderMap, StatusCode};

use super::token::{Grant, Tokens};

pub const LOCAL_HOSTS: [&str; 2] = ["127.0.0.1", "localhost"];
const BEARER: &str = "Bearer ";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    Host,
    Origin,
    Token,
}

impl Refusal {
    pub fn status(self) -> StatusCode {
        match self {
            Refusal::Host | Refusal::Origin => StatusCode::FORBIDDEN,
            Refusal::Token => StatusCode::UNAUTHORIZED,
        }
    }

    pub fn message(self) -> &'static str {
        match self {
            Refusal::Host => "tako's MCP server takes only local requests.",
            Refusal::Origin => "tako's MCP server takes no requests from web pages.",
            Refusal::Token => "Send a live MCP token in the Authorization header.",
        }
    }
}

pub fn allowed_hosts(port: u16) -> Vec<String> {
    LOCAL_HOSTS
        .iter()
        .map(|host| format!("{host}:{port}"))
        .collect()
}

pub fn check(headers: &HeaderMap, port: u16, tokens: &Tokens) -> Result<Arc<Grant>, Refusal> {
    check_host(headers, port)?;
    check_origin(headers)?;
    let token = bearer_token(headers).ok_or(Refusal::Token)?;
    tokens.find(token).ok_or(Refusal::Token)
}

fn check_host(headers: &HeaderMap, port: u16) -> Result<(), Refusal> {
    let host = headers
        .get(HOST)
        .and_then(|value| value.to_str().ok())
        .ok_or(Refusal::Host)?;
    if allowed_hosts(port).iter().any(|allowed| allowed == host) {
        Ok(())
    } else {
        Err(Refusal::Host)
    }
}

fn check_origin(headers: &HeaderMap) -> Result<(), Refusal> {
    if headers.contains_key(ORIGIN) {
        Err(Refusal::Origin)
    } else {
        Ok(())
    }
}

fn bearer_token(headers: &HeaderMap) -> Option<&str> {
    let mut values = headers.get_all(AUTHORIZATION).iter();
    let value = values.next()?.to_str().ok()?;
    if values.next().is_some() {
        return None;
    }
    value.strip_prefix(BEARER)
}

#[cfg(test)]
mod tests {
    use http::HeaderValue;

    use super::*;
    use crate::mcp::token::grant_for;

    const PORT: u16 = 49_152;

    struct Request {
        tokens: Tokens,
        token: String,
        headers: HeaderMap,
    }

    fn request() -> Request {
        let tokens = Tokens::default();
        let token = tokens.issue(grant_for("fake-1")).unwrap();
        let mut headers = HeaderMap::new();
        headers.insert(HOST, HeaderValue::from_static("127.0.0.1:49152"));
        let bearer = HeaderValue::from_str(&format!("Bearer {token}")).unwrap();
        headers.insert(AUTHORIZATION, bearer);
        Request {
            tokens,
            token,
            headers,
        }
    }

    fn checked(request: &Request) -> Result<Arc<Grant>, Refusal> {
        check(&request.headers, PORT, &request.tokens)
    }

    #[test]
    fn a_live_token_from_a_local_host_passes() {
        assert_eq!(checked(&request()).unwrap().arm.0, "fake-1");
    }

    #[test]
    fn localhost_passes_too() {
        let mut request = request();
        let host = HeaderValue::from_static("localhost:49152");
        request.headers.insert(HOST, host);
        assert!(checked(&request).is_ok());
    }

    #[test]
    fn another_host_is_forbidden() {
        let mut request = request();
        let host = HeaderValue::from_static("evil.example.com:49152");
        request.headers.insert(HOST, host);
        assert_eq!(checked(&request).unwrap_err(), Refusal::Host);
    }

    #[test]
    fn another_port_is_forbidden() {
        let mut request = request();
        let host = HeaderValue::from_static("127.0.0.1:80");
        request.headers.insert(HOST, host);
        assert_eq!(checked(&request).unwrap_err(), Refusal::Host);
    }

    #[test]
    fn any_origin_is_forbidden() {
        let mut request = request();
        let origin = HeaderValue::from_static("http://127.0.0.1:49152");
        request.headers.insert(ORIGIN, origin);
        assert_eq!(checked(&request).unwrap_err(), Refusal::Origin);
        assert_eq!(Refusal::Origin.status(), StatusCode::FORBIDDEN);
    }

    #[test]
    fn the_host_is_checked_before_the_token() {
        let mut request = request();
        request.headers.remove(AUTHORIZATION);
        request.headers.remove(HOST);
        assert_eq!(checked(&request).unwrap_err(), Refusal::Host);
    }

    #[test]
    fn a_missing_token_is_unauthorized() {
        let mut request = request();
        request.headers.remove(AUTHORIZATION);
        assert_eq!(checked(&request).unwrap_err(), Refusal::Token);
        assert_eq!(Refusal::Token.status(), StatusCode::UNAUTHORIZED);
    }

    #[test]
    fn a_wrong_token_is_unauthorized() {
        let mut request = request();
        let wrong = HeaderValue::from_static("Bearer wrong");
        request.headers.insert(AUTHORIZATION, wrong);
        assert_eq!(checked(&request).unwrap_err(), Refusal::Token);
    }

    #[test]
    fn an_ended_token_is_unauthorized() {
        let request = request();
        request
            .tokens
            .end_arm(&tako_protocol::arm::ArmId("fake-1".to_string()));
        assert_eq!(checked(&request).unwrap_err(), Refusal::Token);
    }

    #[test]
    fn a_token_without_bearer_is_unauthorized() {
        let mut request = request();
        let bare = HeaderValue::from_str(&request.token).unwrap();
        request.headers.insert(AUTHORIZATION, bare);
        assert_eq!(checked(&request).unwrap_err(), Refusal::Token);
    }
}
