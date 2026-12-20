use std::error::Error;
use std::time::Duration;

use reqwest::blocking::{Client, RequestBuilder, Response};
use reqwest::header::{CONTENT_TYPE, HeaderMap};
use reqwest::{StatusCode, Url};

use super::RelayError;
use super::sign_in::SignInReport;

pub const CONNECT_LIMIT: Duration = Duration::from_secs(10);
pub const JSON: &str = "application/json";
pub const EVENT_STREAM: &str = "text/event-stream";

pub struct Remote {
    pub url: Url,
    headers: HeaderMap,
    client: Client,
    sign_in: Option<SignInReport>,
}

impl Remote {
    pub fn new(
        url: &str,
        headers: HeaderMap,
        sign_in: Option<SignInReport>,
    ) -> Result<Remote, RelayError> {
        let url = parse_url(url)?;
        let client = Client::builder()
            .timeout(None)
            .connect_timeout(CONNECT_LIMIT)
            .build()
            .map_err(|error| RelayError(format!("Can't set up HTTP: {}.", describe(error))))?;
        Ok(Remote {
            url,
            headers,
            client,
            sign_in,
        })
    }

    pub fn get(&self, url: &Url) -> RequestBuilder {
        self.client.get(url.clone()).headers(self.headers.clone())
    }

    pub fn post(&self, url: &Url, message: String) -> RequestBuilder {
        self.client
            .post(url.clone())
            .headers(self.headers.clone())
            .header(CONTENT_TYPE, JSON)
            .body(message)
    }

    pub fn delete(&self, url: &Url) -> RequestBuilder {
        self.client
            .delete(url.clone())
            .headers(self.headers.clone())
    }

    pub fn send(&self, request: RequestBuilder) -> Result<Response, RelayError> {
        let response = request.send().map_err(|error| {
            RelayError(format!("Can't reach {}: {}.", self.url, describe(error)))
        })?;
        match response.status() {
            StatusCode::UNAUTHORIZED => Err(self.needs_sign_in()),
            status if status.is_success() => Ok(response),
            status => Err(RelayError(format!("{} answered {status}.", self.url))),
        }
    }

    fn needs_sign_in(&self) -> RelayError {
        if let Some(report) = &self.sign_in {
            report.send();
        }
        RelayError(format!(
            "Needs sign-in: {} asked for it, and the MCP relay can't sign in. Put a token in the server's headers.",
            self.url
        ))
    }
}

pub fn content_type(response: &Response) -> &str {
    response
        .headers()
        .get(CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default()
}

fn parse_url(url: &str) -> Result<Url, RelayError> {
    match Url::parse(url) {
        Ok(parsed) if matches!(parsed.scheme(), "http" | "https") => Ok(parsed),
        _ => Err(RelayError(format!("{url} isn't an http or https URL."))),
    }
}

fn describe(error: reqwest::Error) -> String {
    let error = error.without_url();
    let mut text = error.to_string();
    let mut source = error.source();
    while let Some(cause) = source {
        text.push_str(": ");
        text.push_str(&cause.to_string());
        source = cause.source();
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_only_http_and_https_urls() {
        assert!(parse_url("https://mcp.example.com/mcp").is_ok());
        assert!(parse_url("http://127.0.0.1:4000/sse").is_ok());
        assert_eq!(
            parse_url("file:///etc/hosts").unwrap_err().0,
            "file:///etc/hosts isn't an http or https URL."
        );
        assert!(parse_url("not a url").is_err());
    }
}
