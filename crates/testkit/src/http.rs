use std::io::{self, Read, Write};
use std::net::TcpStream;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpReply {
    pub status: u16,
    pub body: String,
}

pub fn post(url: &str, headers: &[(&str, &str)], body: &str) -> io::Result<HttpReply> {
    let (authority, path) = split_url(url)?;
    let mut stream = TcpStream::connect(authority)?;
    let mut request = format!(
        "POST {path} HTTP/1.1\r\nConnection: close\r\nContent-Length: {}\r\n",
        body.len()
    );
    if !headers
        .iter()
        .any(|(name, _)| name.eq_ignore_ascii_case("host"))
    {
        request.push_str(&format!("Host: {authority}\r\n"));
    }
    for (name, value) in headers {
        request.push_str(&format!("{name}: {value}\r\n"));
    }
    request.push_str("\r\n");
    request.push_str(body);
    stream.write_all(request.as_bytes())?;
    let mut reply = String::new();
    stream.read_to_string(&mut reply)?;
    parse_reply(&reply)
}

fn split_url(url: &str) -> io::Result<(&str, &str)> {
    let rest = url
        .strip_prefix("http://")
        .ok_or_else(|| invalid(format!("{url} isn't an http:// URL")))?;
    Ok(match rest.find('/') {
        Some(slash) => (&rest[..slash], &rest[slash..]),
        None => (rest, "/"),
    })
}

fn parse_reply(reply: &str) -> io::Result<HttpReply> {
    let (head, body) = reply
        .split_once("\r\n\r\n")
        .ok_or_else(|| invalid(format!("no end of headers in {reply:?}")))?;
    let status = head
        .split(' ')
        .nth(1)
        .and_then(|code| code.parse().ok())
        .ok_or_else(|| invalid(format!("no status in {head:?}")))?;
    Ok(HttpReply {
        status,
        body: body.to_string(),
    })
}

fn invalid(message: String) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_a_url_into_its_authority_and_path() {
        assert_eq!(
            split_url("http://127.0.0.1:4000/mcp").unwrap(),
            ("127.0.0.1:4000", "/mcp")
        );
    }

    #[test]
    fn reads_the_status_and_body() {
        let reply =
            parse_reply("HTTP/1.1 401 Unauthorized\r\ncontent-length: 2\r\n\r\nno").unwrap();
        assert_eq!(
            reply,
            HttpReply {
                status: 401,
                body: "no".to_string()
            }
        );
    }
}
