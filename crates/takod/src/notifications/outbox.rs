use std::collections::VecDeque;
use std::mem;

use tako_protocol::notifier::NotificationKey;

use super::event::Event;

const MOST: usize = 50;

#[derive(Default)]
pub struct Outbox {
    to_post: VecDeque<Event>,
    to_clear: VecDeque<NotificationKey>,
}

impl Outbox {
    pub fn post(&mut self, event: Event) {
        let key = event.about.key();
        self.take_out(&key);
        self.to_post.push_back(event);
        keep_the_newest(&mut self.to_post);
    }

    pub fn clear(&mut self, key: NotificationKey) {
        self.take_out(&key);
        self.to_clear.push_back(key);
        keep_the_newest(&mut self.to_clear);
    }

    pub fn next(&self) -> Option<Event> {
        self.to_post.front().cloned()
    }

    pub fn is_done_with(&mut self, event: &Event) {
        self.to_post.retain(|waiting| waiting != event);
    }

    pub fn take_clears(&mut self) -> Vec<NotificationKey> {
        mem::take(&mut self.to_clear).into()
    }

    fn take_out(&mut self, key: &NotificationKey) {
        self.to_post.retain(|waiting| waiting.about.key() != *key);
        self.to_clear.retain(|waiting| waiting != key);
    }
}

fn keep_the_newest<T>(waiting: &mut VecDeque<T>) {
    while waiting.len() > MOST {
        waiting.pop_front();
    }
}

#[cfg(test)]
mod tests {
    use tako_protocol::bot::BotId;
    use tako_protocol::notifier::About;

    use super::*;

    fn bot(name: &str) -> BotId {
        BotId {
            repo: None,
            name: name.to_string(),
        }
    }

    fn stuck(name: &str) -> Event {
        Event::bot_is_stuck(&bot(name), None)
    }

    fn key(name: &str) -> NotificationKey {
        About::Bot(bot(name)).key()
    }

    fn titles(outbox: &Outbox) -> Vec<&str> {
        let waiting = outbox.to_post.iter();
        waiting.map(|event| event.title.as_str()).collect()
    }

    #[test]
    fn a_newer_one_takes_the_place_of_an_older_one_about_the_same_thing() {
        let mut outbox = Outbox::default();
        let first = stuck("fix-ci");
        outbox.post(first.clone());
        outbox.post(stuck("triage"));
        outbox.post(Event::bot_failed(&bot("fix-ci"), None));
        assert_eq!(titles(&outbox), ["triage is stuck", "fix-ci failed"]);
        outbox.is_done_with(&first);
        assert_eq!(titles(&outbox), ["triage is stuck", "fix-ci failed"]);
    }

    #[test]
    fn what_no_longer_needs_you_isnt_posted() {
        let mut outbox = Outbox::default();
        outbox.post(stuck("fix-ci"));
        outbox.clear(key("fix-ci"));
        assert_eq!(outbox.next(), None);
        assert_eq!(outbox.take_clears(), [key("fix-ci")]);
        assert_eq!(outbox.take_clears(), []);
    }

    #[test]
    fn a_new_one_isnt_cleared_by_an_older_clear() {
        let mut outbox = Outbox::default();
        outbox.clear(key("fix-ci"));
        outbox.post(stuck("fix-ci"));
        assert_eq!(outbox.take_clears(), []);
        assert_eq!(titles(&outbox), ["fix-ci is stuck"]);
    }

    #[test]
    fn only_the_newest_50_wait() {
        let mut outbox = Outbox::default();
        for number in 0..MOST + 2 {
            outbox.post(stuck(&format!("posted-{number}")));
            outbox.clear(key(&format!("cleared-{number}")));
        }
        assert_eq!(outbox.to_post.len(), MOST);
        assert_eq!(outbox.next(), Some(stuck("posted-2")));
        assert_eq!(outbox.take_clears().len(), MOST);
    }
}
