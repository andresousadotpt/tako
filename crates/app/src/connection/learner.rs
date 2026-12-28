use gpui::Context;
use tako_protocol::learner::{LearnerReadParams, LearnerWroteParams};

use super::Connection;

impl Connection {
    pub fn you_read(&self, file: LearnerReadParams, cx: &mut Context<Connection>) {
        self.call(cx, move |takod| takod.learner_read(&file))
            .detach();
    }

    pub fn you_wrote(&self, file: LearnerWroteParams, cx: &mut Context<Connection>) {
        self.call(cx, move |takod| takod.learner_wrote(&file))
            .detach();
    }
}
