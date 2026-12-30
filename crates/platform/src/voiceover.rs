use std::ffi::CStr;

use objc2::ffi::class_addMethod;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, Imp, Sel};
use objc2::{msg_send, sel};

const THE_VIEW_WITH_THE_KEYS: &CStr = c"GPUIView";
const TAKES_NOTHING_AND_GIVES_AN_OBJECT: &CStr = c"@@:";

type WhatHasTheFocus = unsafe extern "C-unwind" fn(&AnyObject, Sel) -> *mut AnyObject;

pub fn follow_the_focus() -> bool {
    AnyClass::get(THE_VIEW_WITH_THE_KEYS).is_some_and(ask_the_view_around)
}

fn ask_the_view_around(inner: &'static AnyClass) -> bool {
    let answer: WhatHasTheFocus = what_the_view_around_says;
    let added = unsafe {
        let answer = std::mem::transmute::<WhatHasTheFocus, Imp>(answer);
        class_addMethod(
            std::ptr::from_ref(inner).cast_mut(),
            sel!(accessibilityFocusedUIElement),
            answer,
            TAKES_NOTHING_AND_GIVES_AN_OBJECT.as_ptr(),
        )
    };
    added.as_bool()
}

unsafe extern "C-unwind" fn what_the_view_around_says(view: &AnyObject, _: Sel) -> *mut AnyObject {
    unsafe {
        let around: Option<Retained<AnyObject>> = msg_send![view, superview];
        around.map_or(std::ptr::null_mut(), |around| {
            msg_send![&around, accessibilityFocusedUIElement]
        })
    }
}

#[cfg(test)]
mod tests {
    use objc2::runtime::NSObject;
    use objc2::{AnyThread, ClassType, DefinedClass, define_class};

    use super::*;

    define_class!(
        #[unsafe(super(NSObject))]
        #[name = "TakoTestViewAround"]
        #[ivars = Retained<NSObject>]
        struct ViewAround;

        impl ViewAround {
            #[unsafe(method(accessibilityFocusedUIElement))]
            fn focused(&self) -> *const NSObject {
                Retained::as_ptr(self.ivars())
            }
        }
    );

    define_class!(
        #[unsafe(super(NSObject))]
        #[name = "TakoTestViewInside"]
        #[ivars = Option<Retained<ViewAround>>]
        struct ViewInside;

        impl ViewInside {
            #[unsafe(method(superview))]
            fn superview(&self) -> *const ViewAround {
                self.ivars().as_ref().map_or(std::ptr::null(), Retained::as_ptr)
            }
        }
    );

    fn inside(around: Option<Retained<ViewAround>>) -> Retained<ViewInside> {
        let view = ViewInside::alloc().set_ivars(around);
        unsafe { msg_send![super(view), init] }
    }

    #[test]
    fn the_view_with_the_keys_gives_the_answer_of_the_view_around_it() {
        assert!(ask_the_view_around(ViewInside::class()));
        let typed_in = NSObject::new();
        let around = ViewAround::alloc().set_ivars(typed_in.clone());
        let around: Retained<ViewAround> = unsafe { msg_send![super(around), init] };
        let has_the_focus = |view: &ViewInside| -> *const NSObject {
            unsafe { msg_send![view, accessibilityFocusedUIElement] }
        };
        let answer = has_the_focus(&inside(Some(around)));
        assert_eq!(answer, Retained::as_ptr(&typed_in));
        assert!(has_the_focus(&inside(None)).is_null());
    }
}
