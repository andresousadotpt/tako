use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};

use tako_integration::{TestTakod, WAIT};
use tako_protocol::types::ClientKind;
use tako_protocol::{Client, Incoming, Takod, method};

fn listen_to(client: &Client) -> Receiver<Incoming> {
    let (sender, received) = mpsc::channel();
    let sender = Mutex::new(sender);
    client.listen(Arc::new(move |incoming| {
        let _ = sender.lock().unwrap().send(incoming);
    }));
    received
}

fn next_request_method(received: &Receiver<Incoming>) -> String {
    loop {
        match received.recv_timeout(WAIT).expect("no message in time") {
            Incoming::Request(request) => return request.method,
            Incoming::Notification(_) => continue,
            Incoming::Closed => panic!("the connection closed first"),
        }
    }
}

#[test]
fn a_listener_gets_requests_from_takod() {
    let takod = TestTakod::start();
    let app = takod.connect_as(ClientKind::App);
    let received = listen_to(&app);
    let cli = takod.connect_as(ClientKind::Cli);
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().to_path_buf();
    std::thread::spawn(move || cli.open_session(vec![path]));
    assert_eq!(next_request_method(&received), method::APP_SHOW_SESSION);
}

#[test]
fn a_listener_hears_the_close_last() {
    let takod = TestTakod::start();
    let app = takod.connect_as(ClientKind::App);
    let received = listen_to(&app);
    Takod::stop_all(&app).unwrap();
    let mut last = None;
    while let Ok(incoming) = received.recv_timeout(WAIT) {
        let closed = incoming == Incoming::Closed;
        last = Some(incoming);
        if closed {
            break;
        }
    }
    assert_eq!(last, Some(Incoming::Closed));
}
