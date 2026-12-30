#![cfg(target_os = "macos")]

use std::env;
use std::process::Command;

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject};
use objc2::{ClassType, define_class, msg_send};

#[path = "mac_keys/guard.rs"]
mod guard;

use guard::{
    TRIED_TO_SHOW_A_WINDOW, end_the_test_on, ways_to_come_to_the_front, ways_to_show_a_window,
};

define_class!(
    #[unsafe(super(NSObject))]
    #[name = "TakoTestNotAWindow"]
    struct NotAWindow;

    impl NotAWindow {
        #[unsafe(method(orderFront:))]
        fn order_front(&self, _sender: Option<&AnyObject>) {}
    }
);

fn guarded() -> Retained<NotAWindow> {
    end_the_test_on(NotAWindow::class(), &ways_to_show_a_window());
    end_the_test_on(NotAWindow::class(), &ways_to_come_to_the_front());
    unsafe { msg_send![NotAWindow::class(), new] }
}

fn exit_code_of(test: &str) -> Option<i32> {
    let tests = env::current_exe().unwrap();
    let ran = Command::new(tests)
        .args(["--exact", test, "--ignored"])
        .output()
        .unwrap();
    ran.status.code()
}

#[test]
#[ignore = "it ends the process: the_guard_ends_the_process runs it"]
fn call_a_method_the_class_has() {
    let object = guarded();
    let _: () = unsafe { msg_send![&object, orderFront: None::<&AnyObject>] };
}

#[test]
#[ignore = "it ends the process: the_guard_ends_the_process runs it"]
fn call_a_method_the_class_lacks() {
    let object = guarded();
    let _: () = unsafe { msg_send![&object, orderFrontRegardless] };
}

#[test]
fn the_guard_ends_the_process() {
    for test in [
        "call_a_method_the_class_has",
        "call_a_method_the_class_lacks",
    ] {
        assert_eq!(exit_code_of(test), Some(TRIED_TO_SHOW_A_WINDOW), "{test}");
    }
}
