use std::collections::HashMap;
use std::io::{self, BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;

#[derive(Default)]
struct Served {
    files: HashMap<String, Vec<u8>>,
    cut_after: Option<usize>,
    starts: Vec<usize>,
}

pub struct FileServer {
    url: String,
    served: Arc<Mutex<Served>>,
}

impl FileServer {
    pub fn start(files: impl IntoIterator<Item = (String, Vec<u8>)>) -> io::Result<FileServer> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let url = format!("http://{}", listener.local_addr()?);
        let served = Arc::new(Mutex::new(Served {
            files: files.into_iter().collect(),
            ..Served::default()
        }));
        let shared = Arc::clone(&served);
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let _ = answer(stream, &shared);
            }
        });
        Ok(FileServer { url, served })
    }

    pub fn url(&self) -> &str {
        &self.url
    }

    pub fn cut_the_next_file_after(&self, bytes: usize) {
        self.with(|served| served.cut_after = Some(bytes));
    }

    pub fn starts(&self) -> Vec<usize> {
        self.with(|served| served.starts.clone())
    }

    fn with<T>(&self, change: impl FnOnce(&mut Served) -> T) -> T {
        change(&mut self.served.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

fn answer(mut stream: TcpStream, served: &Mutex<Served>) -> io::Result<()> {
    let mut lines = BufReader::new(stream.try_clone()?).lines();
    let first = lines.next().transpose()?.unwrap_or_default();
    let name = first
        .split(' ')
        .nth(1)
        .unwrap_or_default()
        .trim_start_matches('/');
    let mut start = 0;
    for line in lines {
        let line = line?.to_lowercase();
        if line.is_empty() {
            break;
        }
        if let Some(range) = line.strip_prefix("range: bytes=") {
            start = range.trim_end_matches('-').parse().unwrap_or(0);
        }
    }
    let mut served = served.lock().unwrap_or_else(PoisonError::into_inner);
    let Some(file) = served.files.get(name).cloned() else {
        return write!(
            stream,
            "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
        );
    };
    served.starts.push(start);
    let cut_after = served.cut_after.take();
    drop(served);
    let rest = &file[start.min(file.len())..];
    let (status, range) = if start == 0 {
        ("200 OK", String::new())
    } else {
        let (last, whole) = (file.len().saturating_sub(1), file.len());
        let range = format!("Content-Range: bytes {start}-{last}/{whole}\r\n");
        ("206 Partial Content", range)
    };
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Length: {}\r\n{range}Connection: close\r\n\r\n",
        rest.len()
    )?;
    let sent = cut_after.unwrap_or(rest.len()).min(rest.len());
    stream.write_all(&rest[..sent])?;
    stream.flush()
}
