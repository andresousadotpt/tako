#[derive(Clone, Copy)]
pub enum LogKind {
    Plain,
    Colored,
    Unicode,
}

impl LogKind {
    pub const ALL: [Self; 3] = [Self::Plain, Self::Colored, Self::Unicode];

    pub fn name(self) -> &'static str {
        match self {
            Self::Plain => "plain",
            Self::Colored => "colored",
            Self::Unicode => "unicode",
        }
    }

    fn line(self, number: usize) -> String {
        let millis = number % 1000;
        let status = [200, 201, 404, 500][number % 4];
        match self {
            Self::Plain => format!(
                "2026-01-01T10:00:00.{millis:03}Z INFO  api::sync request {number} GET /v1/items/{number} status={status} bytes=18231 took={millis}us\r\n"
            ),
            Self::Colored => format!(
                "\x1b[2m2026-01-01T10:00:00.{millis:03}Z\x1b[0m \x1b[32m INFO\x1b[0m \x1b[1;38;5;39mapi::sync\x1b[0m request \x1b[33m{number}\x1b[0m GET /v1/items/{number} \x1b[38;2;200;120;80mstatus={status}\x1b[0m took=\x1b[4m{millis}us\x1b[0m\r\n"
            ),
            Self::Unicode => format!(
                "2026-01-01 10:00:00.{millis:03} → 同期 {number} ✓ café 東京 “items/{number}” status={status} 👩‍💻 took={millis}µs\r\n"
            ),
        }
    }

    pub fn bytes(self, at_least: usize) -> Vec<u8> {
        let mut log = Vec::with_capacity(at_least + 256);
        for number in 0.. {
            if log.len() >= at_least {
                break;
            }
            log.extend_from_slice(self.line(number).as_bytes());
        }
        log
    }

    pub fn lines(self, count: usize) -> Vec<u8> {
        (0..count)
            .flat_map(|number| self.line(number).into_bytes())
            .collect()
    }
}
