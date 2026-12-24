use crate::timestamp;

pub fn ended_at(merged: Option<String>, closed: Option<String>) -> Option<String> {
    timestamp::in_utc(&merged.or(closed)?)
}

#[derive(Debug, PartialEq, Eq)]
pub struct Response<'a> {
    pub status: u16,
    pub etag: Option<&'a str>,
    pub body: &'a str,
}

pub fn parse(printed: &str) -> Option<Response<'_>> {
    let (status_line, mut rest) = printed.split_once('\n')?;
    let status = status_line
        .strip_prefix("HTTP/")?
        .split(' ')
        .nth(1)?
        .trim()
        .parse()
        .ok()?;
    let mut etag = None;
    loop {
        let (line, after) = rest.split_once('\n').unwrap_or((rest, ""));
        rest = after;
        match line.trim_end().split_once(':') {
            Some((name, value)) if name.eq_ignore_ascii_case("etag") => etag = Some(value.trim()),
            Some(_) => {}
            None => break,
        }
    }
    Some(Response {
        status,
        etag,
        body: rest,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_the_status_the_etag_and_the_body() {
        let printed =
            "HTTP/2.0 200 OK\nContent-Type: application/json\r\nEtag: \"1f0c\"\r\n\r\n{\"a\":\n1}";
        let expected = Response {
            status: 200,
            etag: Some("\"1f0c\""),
            body: "{\"a\":\n1}",
        };
        assert_eq!(parse(printed), Some(expected));
    }

    #[test]
    fn a_304_has_no_body() {
        let response = parse("HTTP/2.0 304 Not Modified\nETag: W/\"1f0c\"\r\n\r\n").unwrap();
        assert_eq!(response.status, 304);
        assert_eq!(response.etag, Some("W/\"1f0c\""));
        assert_eq!(response.body, "");
    }

    #[test]
    fn text_with_no_status_line_is_no_response() {
        assert_eq!(parse(""), None);
        assert_eq!(parse("{\"message\":\"Not Found\"}\n"), None);
        assert_eq!(parse("HTTP/2.0 soon\n\n"), None);
    }
}
