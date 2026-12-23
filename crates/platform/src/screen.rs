use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{MainThreadMarker, class, msg_send};
use objc2_foundation::NSString;

pub fn you_type_in() -> Option<u32> {
    MainThreadMarker::new()?;
    unsafe {
        let screen: Option<Retained<AnyObject>> = msg_send![class!(NSScreen), mainScreen];
        let description: Retained<AnyObject> = msg_send![&screen?, deviceDescription];
        let name = NSString::from_str("NSScreenNumber");
        let number: Option<Retained<AnyObject>> = msg_send![&description, objectForKey: &*name];
        Some(msg_send![&number?, unsignedIntValue])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn off_the_main_thread_there_is_no_answer() {
        let asked = std::thread::spawn(you_type_in);
        assert_eq!(asked.join().unwrap(), None);
    }
}
