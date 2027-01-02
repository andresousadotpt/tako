use block2::DynBlock;
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2::{AnyThread, DefinedClass, define_class, msg_send};
use objc2_foundation::{NSObject, NSObjectProtocol};
use objc2_user_notifications::{
    UNNotification, UNNotificationPresentationOptions, UNNotificationResponse,
    UNUserNotificationCenter, UNUserNotificationCenterDelegate,
};

use super::request::click_on;
use crate::click::Click;

define_class!(
    #[unsafe(super(NSObject))]
    #[name = "TakoNotifierDelegate"]
    #[ivars = Box<dyn Fn(Click)>]
    pub struct Delegate;

    unsafe impl NSObjectProtocol for Delegate {}

    unsafe impl UNUserNotificationCenterDelegate for Delegate {
        #[unsafe(method(userNotificationCenter:willPresentNotification:withCompletionHandler:))]
        fn shows_also_in_front(
            &self,
            _center: &UNUserNotificationCenter,
            _notification: &UNNotification,
            done: &DynBlock<dyn Fn(UNNotificationPresentationOptions)>,
        ) {
            done.call((UNNotificationPresentationOptions::Banner
                | UNNotificationPresentationOptions::List
                | UNNotificationPresentationOptions::Sound,));
        }

        #[unsafe(method(userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:))]
        fn was_clicked(
            &self,
            _center: &UNUserNotificationCenter,
            response: &UNNotificationResponse,
            done: &DynBlock<dyn Fn()>,
        ) {
            let request = response.notification().request();
            if let Some(click) = click_on(&request, &response.actionIdentifier()) {
                (self.ivars())(click);
            }
            done.call(());
        }
    }
);

impl Delegate {
    pub fn new(handle: Box<dyn Fn(Click)>) -> Retained<Delegate> {
        let delegate = Delegate::alloc().set_ivars(handle);
        unsafe { msg_send![super(delegate), init] }
    }

    pub fn as_protocol(&self) -> &ProtocolObject<dyn UNUserNotificationCenterDelegate> {
        ProtocolObject::from_ref(self)
    }
}
