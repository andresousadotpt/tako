use std::io::{self, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

const LONGEST_CONNECT: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpReply {
    pub status: u16,
    pub body: String,
}

pub fn post(url: &str, headers: &[(&str, &str)], body: &str) -> io::Result<HttpReply> {
    let (authority, path) = split_url(url)?;
    let mut stream = connect(authority)?;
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

fn connect(authority: &str) -> io::Result<TcpStream> {
    let address: SocketAddr = authority
        .parse()
        .map_err(|_| invalid(format!("{authority} isn't an IP address and a port")))?;
    TcpStream::connect_timeout(&address, LONGEST_CONNECT)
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
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::thread;

    use super::*;
    use crate::file_server::FileServer;

    const CALLS: usize = 500;

    extern "C" fn do_nothing(_: libc::c_int) {}

    #[test]
    fn a_signal_while_it_connects_does_no_harm() {
        let server = FileServer::start([("file".to_string(), b"yes".to_vec())]).unwrap();
        let url = format!("{}/file", server.url());
        let handler: extern "C" fn(libc::c_int) = do_nothing;
        let caller = unsafe {
            libc::signal(libc::SIGCHLD, handler as libc::sighandler_t);
            libc::pthread_self()
        };
        let is_done = AtomicBool::new(false);
        let failed = thread::scope(|scope| {
            scope.spawn(|| {
                while !is_done.load(Ordering::Relaxed) {
                    unsafe { libc::pthread_kill(caller, libc::SIGCHLD) };
                }
            });
            let failed = (0..CALLS).find_map(|_| post(&url, &[], "").err());
            is_done.store(true, Ordering::Relaxed);
            failed
        });
        assert!(failed.is_none(), "{failed:?}");
    }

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
