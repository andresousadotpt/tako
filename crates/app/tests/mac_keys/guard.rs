use std::process;

use objc2::ffi::class_replaceMethod;
use objc2::runtime::{AnyClass, AnyObject, Imp, Sel};
use objc2::sel;

pub const TRIED_TO_SHOW_A_WINDOW: i32 = 70;

type EndTheTest = unsafe extern "C-unwind" fn(&AnyObject, Sel);

pub fn ways_to_show_a_window() -> [Sel; 9] {
    [
        sel!(makeKeyAndOrderFront:),
        sel!(orderFront:),
        sel!(orderFrontRegardless),
        sel!(orderBack:),
        sel!(orderWindow:relativeTo:),
        sel!(makeKeyWindow),
        sel!(setIsVisible:),
        sel!(deminiaturize:),
        sel!(toggleFullScreen:),
    ]
}

pub fn ways_to_come_to_the_front() -> [Sel; 3] {
    [
        sel!(activate),
        sel!(activateIgnoringOtherApps:),
        sel!(unhide:),
    ]
}

pub fn end_the_test_on(class: &'static AnyClass, methods: &[Sel]) {
    for method in methods {
        let instead = instead_of_the_method();
        unsafe {
            class_replaceMethod(
                std::ptr::from_ref(class).cast_mut(),
                *method,
                instead,
                c"v@:".as_ptr(),
            );
        }
        let now = class.instance_method(*method).unwrap().implementation();
        assert!(
            std::ptr::fn_addr_eq(now, instead),
            "{class} {method} isn't guarded"
        );
    }
}

fn instead_of_the_method() -> Imp {
    let end: EndTheTest = end_the_test;
    unsafe { std::mem::transmute::<EndTheTest, Imp>(end) }
}

unsafe extern "C-unwind" fn end_the_test(_: &AnyObject, method: Sel) {
    eprintln!("The test ends: {method} would show a window");
    process::exit(TRIED_TO_SHOW_A_WINDOW);
}
