use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{MainThreadMarker, msg_send};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

pub fn remove(window: &impl HasWindowHandle) {
    let Ok(handle) = window.window_handle() else {
        return;
    };
    let RawWindowHandle::AppKit(handle) = handle.as_raw() else {
        return;
    };
    if MainThreadMarker::new().is_none() {
        return;
    }
    let view = handle.ns_view.cast::<AnyObject>();
    unsafe {
        let window: Option<Retained<AnyObject>> = msg_send![view.as_ref(), window];
        if let Some(window) = window {
            let _: () = msg_send![&window, setHasShadow: false];
        }
    }
}
