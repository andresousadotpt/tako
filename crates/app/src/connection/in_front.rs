use gpui::Context;
use tako_protocol::notifier::AppInFrontParams;

use super::Connection;
use crate::link_state::LinkState;

impl Connection {
    pub fn set_in_front(&mut self, in_front: bool, cx: &mut Context<Connection>) {
        if self.is_in_front != in_front {
            self.is_in_front = in_front;
            self.say_if_in_front(cx);
        }
    }

    pub(super) fn say_if_in_front(&self, cx: &mut Context<Connection>) {
        if self.state == LinkState::Connected {
            let params = AppInFrontParams {
                in_front: self.is_in_front,
            };
            self.call(cx, move |takod| takod.say_if_in_front(&params))
                .detach();
        }
    }
}
