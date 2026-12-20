use std::io::{self, Write};
use std::sync::{Arc, Mutex, PoisonError};

use super::RelayError;

#[derive(Clone)]
pub struct Output {
    writer: Arc<Mutex<Box<dyn Write + Send>>>,
}

impl Output {
    pub fn new(writer: Box<dyn Write + Send>) -> Output {
        Output {
            writer: Arc::new(Mutex::new(writer)),
        }
    }

    pub fn stdout() -> Output {
        Output::new(Box::new(io::stdout()))
    }

    pub fn write_message(&self, message: &str) -> Result<(), RelayError> {
        let line = one_line(message);
        if line.is_empty() {
            return Ok(());
        }
        let mut writer = self.writer.lock().unwrap_or_else(PoisonError::into_inner);
        writeln!(writer, "{line}")
            .and_then(|()| writer.flush())
            .map_err(|error| RelayError(format!("Can't write to the agent: {error}.")))
    }
}

fn one_line(message: &str) -> String {
    message.replace(['\r', '\n'], " ").trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Default)]
    struct Shared(Arc<Mutex<Vec<u8>>>);

    impl Write for Shared {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.0.lock().unwrap().write(bytes)
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn writes_each_message_on_one_line() {
        let shared = Shared::default();
        let output = Output::new(Box::new(shared.clone()));
        output.write_message("{\n  \"id\": 1\r\n}\n").unwrap();
        output.write_message("  ").unwrap();
        output.write_message("{\"id\":2}").unwrap();
        let written = String::from_utf8(shared.0.lock().unwrap().clone()).unwrap();
        assert_eq!(written, "{   \"id\": 1  }\n{\"id\":2}\n");
    }
}
