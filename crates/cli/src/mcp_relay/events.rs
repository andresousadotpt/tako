use std::io::{self, BufRead};

pub const MESSAGE: &str = "message";
pub const ENDPOINT: &str = "endpoint";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SseEvent {
    pub name: String,
    pub data: String,
}

pub struct SseEvents<R> {
    reader: R,
    name: String,
    data: Vec<String>,
    done: bool,
}

impl<R: BufRead> SseEvents<R> {
    pub fn new(reader: R) -> SseEvents<R> {
        SseEvents {
            reader,
            name: String::new(),
            data: Vec::new(),
            done: false,
        }
    }

    fn next_event(&mut self) -> io::Result<Option<SseEvent>> {
        let mut line = String::new();
        loop {
            line.clear();
            if self.reader.read_line(&mut line)? == 0 {
                return Ok(None);
            }
            let line = line.trim_end_matches(['\r', '\n']);
            if line.is_empty() {
                if let Some(event) = self.dispatch() {
                    return Ok(Some(event));
                }
                continue;
            }
            self.read_field(line);
        }
    }

    fn read_field(&mut self, line: &str) {
        let (field, value) = line.split_once(':').unwrap_or((line, ""));
        let value = value.strip_prefix(' ').unwrap_or(value);
        match field {
            "event" => self.name = value.to_string(),
            "data" => self.data.push(value.to_string()),
            _ => {}
        }
    }

    fn dispatch(&mut self) -> Option<SseEvent> {
        let name = std::mem::take(&mut self.name);
        let data = std::mem::take(&mut self.data);
        if data.is_empty() {
            return None;
        }
        Some(SseEvent {
            name: if name.is_empty() {
                MESSAGE.to_string()
            } else {
                name
            },
            data: data.join("\n"),
        })
    }
}

impl<R: BufRead> Iterator for SseEvents<R> {
    type Item = io::Result<SseEvent>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.done {
            return None;
        }
        let next = self.next_event().transpose();
        if !matches!(next, Some(Ok(_))) {
            self.done = true;
        }
        next
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn events(text: &str) -> Vec<SseEvent> {
        SseEvents::new(text.as_bytes())
            .map(Result::unwrap)
            .collect()
    }

    fn event(name: &str, data: &str) -> SseEvent {
        SseEvent {
            name: name.to_string(),
            data: data.to_string(),
        }
    }

    #[test]
    fn reads_named_events_and_defaults_to_message() {
        let text = "event: endpoint\ndata: /messages?session=1\n\ndata: {\"id\":1}\n\n";
        assert_eq!(
            events(text),
            [
                event(ENDPOINT, "/messages?session=1"),
                event(MESSAGE, "{\"id\":1}")
            ]
        );
    }

    #[test]
    fn joins_data_lines_and_skips_comments_and_ids() {
        let text = ": keep alive\nid: 7\nretry: 100\ndata: {\"a\":\r\ndata:1}\r\n\r\n";
        assert_eq!(events(text), [event(MESSAGE, "{\"a\":\n1}")]);
    }

    #[test]
    fn an_event_without_data_is_dropped() {
        assert_eq!(events("event: ping\n\n"), []);
    }

    #[test]
    fn an_event_cut_off_at_the_end_is_dropped() {
        assert_eq!(events("data: {\"id\":1}\n"), []);
    }
}
