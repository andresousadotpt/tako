use std::cell::{Cell, RefCell};
use std::rc::Rc;

use global_hotkey::hotkey::HotKey;
use gpui::{DisplayId, Window};

use crate::shortcut::host::{Host, Refusal};

#[derive(Default)]
pub struct FakeHost {
    pub registered: RefCell<Vec<HotKey>>,
    pub asked: Cell<u32>,
    pub refuses: Cell<Option<Refusal>>,
    pub said_it_opens_tako: Cell<bool>,
    pub shadows_removed: Cell<u32>,
}

impl Host for Rc<FakeHost> {
    fn register(&self, hotkey: HotKey) -> Result<(), Refusal> {
        self.asked.set(self.asked.get() + 1);
        match self.refuses.get() {
            Some(refusal) => Err(refusal),
            None => {
                self.registered.borrow_mut().push(hotkey);
                Ok(())
            }
        }
    }

    fn unregister(&self, hotkey: HotKey) {
        self.registered.borrow_mut().retain(|held| *held != hotkey);
    }

    fn said_it_opens_tako(&self) -> bool {
        self.said_it_opens_tako.get()
    }

    fn remember_it_opens_tako(&self) {
        self.said_it_opens_tako.set(true);
    }

    fn screen_you_type_in(&self) -> Option<DisplayId> {
        None
    }

    fn remove_the_macos_shadow(&self, _: &Window) {
        self.shadows_removed.set(self.shadows_removed.get() + 1);
    }
}
