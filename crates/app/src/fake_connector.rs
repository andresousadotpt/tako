use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use tako_protocol::Takod;
use tako_testkit::FakeTakod;

use crate::connector::{Connector, StartError};

pub struct FakeConnector {
    pub takod: Arc<FakeTakod>,
    pub reachable: AtomicBool,
    pub starts: AtomicU32,
}

impl Connector for FakeConnector {
    fn connect(&self) -> Result<Arc<dyn Takod>, String> {
        if self.reachable.load(Ordering::SeqCst) {
            Ok(self.takod.clone())
        } else {
            Err("Connection refused".to_string())
        }
    }

    fn start_takod(&self) -> Result<(), StartError> {
        self.starts.fetch_add(1, Ordering::SeqCst);
        Ok(())
    }
}

impl FakeConnector {
    pub fn new(takod: Arc<FakeTakod>, reachable: bool) -> FakeConnector {
        FakeConnector {
            takod,
            reachable: AtomicBool::new(reachable),
            starts: AtomicU32::new(0),
        }
    }
}
