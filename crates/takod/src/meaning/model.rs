use std::fmt;
use std::io::{self, BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use tako_protocol::meaning::{ModelAnswer, ModelAsk, VECTOR_BYTES};

const NICE: &str = "/usr/bin/nice";
const LOW_PRIORITY: &str = "10";
const LONGEST_ANSWER: Duration = Duration::from_secs(120);
const STOP_CHECK: Duration = Duration::from_millis(100);
const LET_A_SEARCH_GO_FIRST: Duration = Duration::from_millis(5);

#[derive(Debug)]
pub enum ModelError {
    CantStart(io::Error),
    Refused(String),
    Quit,
}

impl fmt::Display for ModelError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ModelError::CantStart(error) => write!(formatter, "The model can't start: {error}"),
            ModelError::Refused(reason) => write!(formatter, "The model failed: {reason}"),
            ModelError::Quit => write!(formatter, "The model stopped"),
        }
    }
}

pub struct ModelPaths {
    pub model: PathBuf,
    pub tokenizer: PathBuf,
}

pub struct Model {
    program: PathBuf,
    files: ModelPaths,
    running: Mutex<Option<Running>>,
    searches: AtomicUsize,
    stopping: Arc<AtomicBool>,
}

struct Running {
    child: Child,
    asks: ChildStdin,
    answers: Receiver<ModelAnswer>,
    last_used: Instant,
}

struct Search<'m>(&'m AtomicUsize);

impl<'m> Search<'m> {
    fn new(searches: &'m AtomicUsize) -> Search<'m> {
        searches.fetch_add(1, Ordering::Relaxed);
        Search(searches)
    }
}

impl Drop for Search<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Relaxed);
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Model {
    pub fn new(program: PathBuf, files: ModelPaths, stopping: Arc<AtomicBool>) -> Model {
        Model {
            program,
            files,
            running: Mutex::new(None),
            searches: AtomicUsize::new(0),
            stopping,
        }
    }

    pub fn query(&self, text: &str) -> Result<Vec<i8>, ModelError> {
        let _search = Search::new(&self.searches);
        self.vector(&ModelAsk::Query(text.to_string()))
    }

    pub fn document(&self, text: String) -> Result<Vec<i8>, ModelError> {
        while self.searches.load(Ordering::Relaxed) > 0 {
            thread::sleep(LET_A_SEARCH_GO_FIRST);
        }
        self.vector(&ModelAsk::Document(text))
    }

    pub fn is_running(&self) -> bool {
        self.running().is_some()
    }

    pub fn quit(&self) {
        *self.running() = None;
    }

    pub fn quit_after(&self, unused: Duration) {
        let mut running = self.running();
        if running
            .as_ref()
            .is_some_and(|running| running.last_used.elapsed() >= unused)
        {
            *running = None;
        }
    }

    fn running(&self) -> MutexGuard<'_, Option<Running>> {
        self.running.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn vector(&self, ask: &ModelAsk) -> Result<Vec<i8>, ModelError> {
        let mut slot = self.running();
        let mut running = match slot.take() {
            Some(running) => running,
            None => self.start()?,
        };
        let answer = running
            .send(ask)
            .map_err(|_| ModelError::Quit)
            .and_then(|()| self.wait(&running));
        let vector = match answer? {
            ModelAnswer::Vector(vector) if vector.len() == VECTOR_BYTES => Ok(vector),
            ModelAnswer::Failed(reason) => Err(ModelError::Refused(reason)),
            ModelAnswer::Vector(_) | ModelAnswer::Ready => return Err(ModelError::Quit),
        };
        running.last_used = Instant::now();
        *slot = Some(running);
        vector
    }

    fn start(&self) -> Result<Running, ModelError> {
        let mut child = Command::new(NICE)
            .args(["-n", LOW_PRIORITY])
            .arg(&self.program)
            .arg(&self.files.model)
            .arg(&self.files.tokenizer)
            .env_clear()
            .current_dir("/")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(ModelError::CantStart)?;
        let pipes = child.stdin.take().zip(child.stdout.take());
        let (asks, answers) = pipes.ok_or(ModelError::Quit)?;
        let running = Running {
            child,
            asks,
            answers: listen(answers),
            last_used: Instant::now(),
        };
        match self.wait(&running)? {
            ModelAnswer::Ready => Ok(running),
            ModelAnswer::Failed(reason) => Err(ModelError::Refused(reason)),
            ModelAnswer::Vector(_) => Err(ModelError::Quit),
        }
    }

    fn wait(&self, running: &Running) -> Result<ModelAnswer, ModelError> {
        let started = Instant::now();
        loop {
            match running.answers.recv_timeout(STOP_CHECK) {
                Ok(answer) => return Ok(answer),
                Err(RecvTimeoutError::Disconnected) => return Err(ModelError::Quit),
                Err(RecvTimeoutError::Timeout) => {
                    let is_late = started.elapsed() > LONGEST_ANSWER;
                    if is_late || self.stopping.load(Ordering::Relaxed) {
                        return Err(ModelError::Quit);
                    }
                }
            }
        }
    }
}

impl Running {
    fn send(&mut self, ask: &ModelAsk) -> io::Result<()> {
        let mut line = serde_json::to_vec(ask)?;
        line.push(b'\n');
        self.asks.write_all(&line)?;
        self.asks.flush()
    }
}

fn listen(answers: ChildStdout) -> Receiver<ModelAnswer> {
    let (sender, received) = mpsc::channel();
    thread::spawn(move || {
        for line in BufReader::new(answers).lines().map_while(Result::ok) {
            let Ok(answer) = serde_json::from_str(&line) else {
                break;
            };
            if sender.send(answer).is_err() {
                break;
            }
        }
    });
    received
}
