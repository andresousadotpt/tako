mod center;
mod delegate;
mod request;

use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy};
use objc2_foundation::NSBundle;
use objc2_user_notifications::UNUserNotificationCenter;

pub use self::center::MacCenter;
use self::delegate::Delegate;
use crate::click::Click;

pub fn is_in_a_bundle() -> bool {
    NSBundle::mainBundle().bundleIdentifier().is_some()
}

#[must_use = "macOS drops a click when its delegate is gone"]
pub struct HearsClicks(#[expect(dead_code)] Retained<Delegate>);

pub fn on_click(handle: impl Fn(Click) + 'static) -> HearsClicks {
    let delegate = Delegate::new(Box::new(handle));
    let center = UNUserNotificationCenter::currentNotificationCenter();
    center.setDelegate(Some(delegate.as_protocol()));
    center.setNotificationCategories(&request::categories());
    HearsClicks(delegate)
}

pub fn run(main_thread: MainThreadMarker) {
    let app = NSApplication::sharedApplication(main_thread);
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    app.run();
}
