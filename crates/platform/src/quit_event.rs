use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, Sel};
use objc2::{AnyThread, DefinedClass, class, define_class, msg_send, sel};

const CORE_EVENT_CLASS: u32 = u32::from_be_bytes(*b"aevt");
const QUIT_EVENT: u32 = u32::from_be_bytes(*b"quit");

define_class!(
    #[unsafe(super(NSObject))]
    #[name = "TakoQuitEventHandler"]
    #[ivars = Box<dyn Fn()>]
    struct QuitEventHandler;

    impl QuitEventHandler {
        #[unsafe(method(quitAsked:withReply:))]
        fn quit_asked(&self, _event: Option<&AnyObject>, _reply: Option<&AnyObject>) {
            (self.ivars())();
        }
    }
);

impl QuitEventHandler {
    fn new(quit_asked: Box<dyn Fn()>) -> Retained<QuitEventHandler> {
        let handler = QuitEventHandler::alloc().set_ivars(quit_asked);
        unsafe { msg_send![super(handler), init] }
    }

    fn selector() -> Sel {
        sel!(quitAsked:withReply:)
    }
}

pub fn when_quit_is_asked(quit_asked: impl Fn() + 'static) {
    let kept_for_the_whole_run = Retained::into_raw(QuitEventHandler::new(Box::new(quit_asked)));
    unsafe {
        let manager: Retained<AnyObject> =
            msg_send![class!(NSAppleEventManager), sharedAppleEventManager];
        let _: () = msg_send![
            &manager,
            setEventHandler: kept_for_the_whole_run,
            andSelector: QuitEventHandler::selector(),
            forEventClass: CORE_EVENT_CLASS,
            andEventID: QUIT_EVENT,
        ];
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use super::*;

    #[test]
    fn a_quit_event_calls_the_function() {
        let asked = Rc::new(Cell::new(0));
        let counted = asked.clone();
        let handler = QuitEventHandler::new(Box::new(move || counted.set(counted.get() + 1)));
        let nothing: *const AnyObject = std::ptr::null();
        let _: () = unsafe { msg_send![&handler, quitAsked: nothing, withReply: nothing] };
        assert_eq!(asked.get(), 1);
    }

    #[test]
    fn macos_accepts_the_handler() {
        when_quit_is_asked(|| {});
    }
}
