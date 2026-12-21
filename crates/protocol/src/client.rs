use std::collections::HashMap;
use std::fmt;
use std::io::{self, BufReader, Write};
use std::net::Shutdown;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::Duration;

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::error::RpcError;
use crate::frame::{self, Frame, MAX_LINE_BYTES};
use crate::message::{Message, Notification, Outcome, Request, Response};
use crate::method;
use crate::takod::{Incoming, Listener};
use crate::terminal::AppCheckCode;
use crate::types::{
    ClientKind, Empty, HelloParams, HelloResult, SecretCheckResult, SecretNameParams,
    SecretSetParams, SessionListResult, SessionOpenParams, SessionOpenResult, Status,
    StopAllResult,
};
use crate::{PROTOCOL, VERSION};

pub const CALL_TIMEOUT: Duration = Duration::from_secs(10);

type Pending = Arc<Mutex<Option<HashMap<u64, Sender<Outcome>>>>>;
type Shared<T> = Arc<Mutex<Receiver<T>>>;

#[derive(Debug)]
pub enum CallError {
    Rpc(RpcError),
    Closed,
    TimedOut(Duration),
    Io(io::Error),
    Json(serde_json::Error),
}

impl fmt::Display for CallError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CallError::Rpc(error) => write!(formatter, "{}", error.message),
            CallError::Closed => formatter.write_str("takod closed the connection"),
            CallError::TimedOut(limit) => write!(
                formatter,
                "takod didn't answer in {} seconds",
                limit.as_secs()
            ),
            CallError::Io(error) => write!(formatter, "{error}"),
            CallError::Json(error) => write!(formatter, "takod sent a bad message: {error}"),
        }
    }
}

impl std::error::Error for CallError {}

pub struct Client {
    writer: Mutex<UnixStream>,
    next_id: AtomicU64,
    pending: Pending,
    notifications: Shared<Notification>,
    requests: Shared<Request>,
    is_checked_app: Mutex<bool>,
}

impl Client {
    pub fn connect(socket: &Path) -> io::Result<Client> {
        let stream = UnixStream::connect(socket)?;
        let read_stream = stream.try_clone()?;
        let pending: Pending = Arc::new(Mutex::new(Some(HashMap::new())));
        let (notification_sender, notifications) = mpsc::channel();
        let (request_sender, requests) = mpsc::channel();
        let inbox = Inbox {
            pending: Arc::clone(&pending),
            notifications: notification_sender,
            requests: request_sender,
        };
        thread::spawn(move || inbox.read_from(read_stream));
        Ok(Client {
            writer: Mutex::new(stream),
            next_id: AtomicU64::new(1),
            pending,
            notifications: Arc::new(Mutex::new(notifications)),
            requests: Arc::new(Mutex::new(requests)),
            is_checked_app: Mutex::new(false),
        })
    }

    pub fn notifications(&self) -> MutexGuard<'_, Receiver<Notification>> {
        lock(&self.notifications)
    }

    pub fn requests(&self) -> MutexGuard<'_, Receiver<Request>> {
        lock(&self.requests)
    }

    pub fn listen(&self, listener: Listener) {
        let notifications = Arc::clone(&self.notifications);
        let notification_listener = Arc::clone(&listener);
        let notification_thread = thread::spawn(move || {
            forward(&notifications, |notification| {
                notification_listener(Incoming::Notification(notification))
            })
        });
        let requests = Arc::clone(&self.requests);
        thread::spawn(move || {
            forward(&requests, |request| listener(Incoming::Request(request)));
            let _ = notification_thread.join();
            listener(Incoming::Closed);
        });
    }

    pub fn call<R: DeserializeOwned>(
        &self,
        method: &str,
        params: Option<Value>,
    ) -> Result<R, CallError> {
        self.call_within(CALL_TIMEOUT, method, params)
    }

    fn call_within<R: DeserializeOwned>(
        &self,
        limit: Duration,
        method: &str,
        params: Option<Value>,
    ) -> Result<R, CallError> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let reply = self.expect_reply(id)?;
        if let Err(error) = self.send(&Request::new(id, method, params)) {
            self.forget_reply(id);
            return Err(error);
        }
        let outcome = reply.recv_timeout(limit).map_err(|error| match error {
            RecvTimeoutError::Timeout => CallError::TimedOut(limit),
            RecvTimeoutError::Disconnected => CallError::Closed,
        })?;
        match outcome {
            Outcome::Success(result) => serde_json::from_value(result).map_err(CallError::Json),
            Outcome::Failure(error) => Err(CallError::Rpc(error)),
        }
    }

    pub fn call_with<R: DeserializeOwned>(
        &self,
        method: &str,
        params: &impl Serialize,
    ) -> Result<R, CallError> {
        self.call(method, Some(to_params(params)?))
    }

    pub fn call_with_within<R: DeserializeOwned>(
        &self,
        limit: Duration,
        method: &str,
        params: &impl Serialize,
    ) -> Result<R, CallError> {
        self.call_within(limit, method, Some(to_params(params)?))
    }

    pub fn call_as_app<R: DeserializeOwned>(
        &self,
        method: &str,
        params: &impl Serialize,
    ) -> Result<R, CallError> {
        self.pass_app_check()?;
        self.call_with(method, params)
    }

    fn pass_app_check(&self) -> Result<(), CallError> {
        let mut is_checked = lock(&self.is_checked_app);
        if !*is_checked {
            let code: AppCheckCode = self.call(method::APP_CHECK_START, None)?;
            let _: Empty = self.call_with(method::APP_CHECK_FINISH, &code)?;
            *is_checked = true;
        }
        Ok(())
    }

    pub fn respond(&self, id: u64, outcome: Outcome) -> Result<(), CallError> {
        self.send(&Response {
            jsonrpc: Default::default(),
            id: Some(id),
            outcome,
        })
    }

    pub fn hello(&self, client: ClientKind) -> Result<HelloResult, CallError> {
        self.hello_with_protocol(client, PROTOCOL)
    }

    pub fn hello_with_protocol(
        &self,
        client: ClientKind,
        protocol: u32,
    ) -> Result<HelloResult, CallError> {
        let params = HelloParams {
            protocol,
            client,
            version: VERSION.to_string(),
        };
        self.call(method::HELLO, Some(to_params(&params)?))
    }

    pub fn ping(&self) -> Result<Empty, CallError> {
        self.call(method::PING, None)
    }

    pub fn status(&self) -> Result<Status, CallError> {
        self.call(method::STATUS, None)
    }

    pub fn quit_when_idle(&self) -> Result<Empty, CallError> {
        self.call(method::QUIT_WHEN_IDLE, None)
    }

    pub fn stop_all(&self) -> Result<StopAllResult, CallError> {
        self.call(method::STOP_ALL, None)
    }

    pub fn open_session(&self, folders: Vec<PathBuf>) -> Result<SessionOpenResult, CallError> {
        let params = SessionOpenParams {
            folders,
            model: None,
            new: false,
        };
        self.open_session_with(&params)
    }

    pub fn open_new_session(&self, folders: Vec<PathBuf>) -> Result<SessionOpenResult, CallError> {
        let params = SessionOpenParams {
            folders,
            model: None,
            new: true,
        };
        self.open_session_with(&params)
    }

    pub fn open_session_with(
        &self,
        params: &SessionOpenParams,
    ) -> Result<SessionOpenResult, CallError> {
        self.call(method::SESSION_OPEN, Some(to_params(params)?))
    }

    pub fn list_sessions(&self) -> Result<SessionListResult, CallError> {
        self.call(method::SESSION_LIST, None)
    }

    pub fn set_secret(&self, name: &str, value: &str) -> Result<Empty, CallError> {
        let params = SecretSetParams {
            name: name.to_string(),
            value: value.to_string(),
        };
        self.call(method::SECRET_SET, Some(to_params(&params)?))
    }

    pub fn check_secret(&self, name: &str) -> Result<SecretCheckResult, CallError> {
        self.call(method::SECRET_CHECK, Some(secret_name(name)?))
    }

    pub fn delete_secret(&self, name: &str) -> Result<Empty, CallError> {
        self.call(method::SECRET_DELETE, Some(secret_name(name)?))
    }

    fn send(&self, message: &impl Serialize) -> Result<(), CallError> {
        let line = frame::encode_line(message).map_err(CallError::Json)?;
        let mut writer = self.writer.lock().unwrap_or_else(PoisonError::into_inner);
        writer.write_all(&line).map_err(CallError::Io)
    }

    fn expect_reply(&self, id: u64) -> Result<Receiver<Outcome>, CallError> {
        let (sender, receiver) = mpsc::channel();
        let mut pending = lock(&self.pending);
        let waiting = pending.as_mut().ok_or(CallError::Closed)?;
        waiting.insert(id, sender);
        Ok(receiver)
    }

    fn forget_reply(&self, id: u64) {
        if let Some(waiting) = lock(&self.pending).as_mut() {
            waiting.remove(&id);
        }
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        let writer = self.writer.lock().unwrap_or_else(PoisonError::into_inner);
        let _ = writer.shutdown(Shutdown::Both);
    }
}

fn secret_name(name: &str) -> Result<Value, CallError> {
    to_params(&SecretNameParams {
        name: name.to_string(),
    })
}

fn to_params(params: &impl Serialize) -> Result<Value, CallError> {
    serde_json::to_value(params).map_err(CallError::Json)
}

fn forward<T>(receiver: &Mutex<Receiver<T>>, deliver: impl Fn(T)) {
    let receiver = lock(receiver);
    while let Ok(message) = receiver.recv() {
        deliver(message);
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

struct Inbox {
    pending: Pending,
    notifications: Sender<Notification>,
    requests: Sender<Request>,
}

impl Inbox {
    fn read_from(self, stream: UnixStream) {
        let mut reader = BufReader::new(stream);
        while let Ok(Frame::Line(line)) = frame::read_frame(&mut reader, MAX_LINE_BYTES) {
            if let Ok(message) = Message::parse(&line) {
                self.hand_over(message);
            }
        }
        lock(&self.pending).take();
    }

    fn hand_over(&self, message: Message) {
        match message {
            Message::Response(response) => self.deliver(response),
            Message::Notification(notification) => {
                let _ = self.notifications.send(notification);
            }
            Message::Request(request) => {
                let _ = self.requests.send(request);
            }
        }
    }

    fn deliver(&self, response: Response) {
        let Some(id) = response.id else {
            return;
        };
        let waiting = lock(&self.pending)
            .as_mut()
            .and_then(|waiting| waiting.remove(&id));
        if let Some(sender) = waiting {
            let _ = sender.send(response.outcome);
        }
    }
}
