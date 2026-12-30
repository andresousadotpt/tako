use core_foundation::array::CFArray;
use core_foundation::base::{CFType, TCFType};
use core_foundation::dictionary::CFDictionary;
use core_foundation::number::CFNumber;
use core_foundation::string::CFString;
use core_foundation_sys::string::CFStringRef;
use core_graphics::display::CGDisplay;
use core_graphics::geometry::{CGPoint, CGRect};
use core_graphics::window::{
    copy_window_info, kCGNullWindowID, kCGWindowBounds, kCGWindowLayer,
    kCGWindowListExcludeDesktopElements, kCGWindowListOptionOnScreenOnly, kCGWindowOwnerPID,
};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{MainThreadMarker, class, msg_send};
use objc2_foundation::NSString;

const NORMAL_LAYER: i32 = 0;

type Described = CFDictionary<CFString, CFType>;

#[derive(Clone, Copy)]
struct AppWindow {
    app: i32,
    layer: i32,
    bounds: CGRect,
}

#[derive(Clone, Copy)]
struct Screen {
    id: u32,
    bounds: CGRect,
}

pub fn you_type_in() -> Option<u32> {
    MainThreadMarker::new()?;
    screen_of_the_front_app().or_else(main_screen)
}

fn screen_of_the_front_app() -> Option<u32> {
    let window = front_window(&windows_front_to_back(), front_app()?)?;
    screen_with(center(window.bounds), &screens())
}

fn front_window(front_to_back: &[AppWindow], app: i32) -> Option<AppWindow> {
    front_to_back
        .iter()
        .find(|window| window.app == app && window.layer == NORMAL_LAYER)
        .copied()
}

fn screen_with(point: CGPoint, screens: &[Screen]) -> Option<u32> {
    screens
        .iter()
        .find(|screen| screen.bounds.contains(&point))
        .map(|screen| screen.id)
}

fn center(bounds: CGRect) -> CGPoint {
    CGPoint::new(
        bounds.origin.x + bounds.size.width / 2.,
        bounds.origin.y + bounds.size.height / 2.,
    )
}

fn front_app() -> Option<i32> {
    unsafe {
        let workspace: Retained<AnyObject> = msg_send![class!(NSWorkspace), sharedWorkspace];
        let app: Option<Retained<AnyObject>> = msg_send![&workspace, frontmostApplication];
        Some(msg_send![&app?, processIdentifier])
    }
}

fn windows_front_to_back() -> Vec<AppWindow> {
    let shown = kCGWindowListOptionOnScreenOnly | kCGWindowListExcludeDesktopElements;
    let Some(list) = copy_window_info(shown, kCGNullWindowID) else {
        return Vec::new();
    };
    let list: CFArray<Described> =
        unsafe { CFArray::wrap_under_get_rule(list.as_concrete_TypeRef()) };
    list.iter()
        .filter_map(|described| app_window(&described))
        .collect()
}

fn app_window(described: &Described) -> Option<AppWindow> {
    let (app, layer, bounds) = unsafe { (kCGWindowOwnerPID, kCGWindowLayer, kCGWindowBounds) };
    let bounds = value(described, bounds)?.downcast::<CFDictionary>()?;
    Some(AppWindow {
        app: value(described, app)?.downcast::<CFNumber>()?.to_i32()?,
        layer: value(described, layer)?.downcast::<CFNumber>()?.to_i32()?,
        bounds: CGRect::from_dict_representation(&bounds)?,
    })
}

fn value(described: &Described, name: CFStringRef) -> Option<CFType> {
    let name = unsafe { CFString::wrap_under_get_rule(name) };
    described.find(&name).map(|value| value.clone())
}

fn screens() -> Vec<Screen> {
    let ids = CGDisplay::active_displays().unwrap_or_default();
    ids.into_iter()
        .map(|id| Screen {
            id,
            bounds: CGDisplay::new(id).bounds(),
        })
        .collect()
}

fn main_screen() -> Option<u32> {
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
    use core_graphics::geometry::CGSize;

    use super::*;

    const TAKO: i32 = 10;
    const OTHER_APP: i32 = 20;
    const MAIN: u32 = 2;
    const SECOND: u32 = 3;

    fn rect(x: f64, y: f64, width: f64, height: f64) -> CGRect {
        CGRect::new(&CGPoint::new(x, y), &CGSize::new(width, height))
    }

    fn two_screens() -> [Screen; 2] {
        [
            Screen {
                id: MAIN,
                bounds: rect(0., 0., 3440., 1440.),
            },
            Screen {
                id: SECOND,
                bounds: rect(0., -1440., 3440., 1440.),
            },
        ]
    }

    fn window(app: i32, bounds: CGRect) -> AppWindow {
        AppWindow {
            app,
            layer: NORMAL_LAYER,
            bounds,
        }
    }

    fn screen_of(front_to_back: &[AppWindow], app: i32) -> Option<u32> {
        let window = front_window(front_to_back, app)?;
        screen_with(center(window.bounds), &two_screens())
    }

    #[test]
    fn a_full_screen_app_on_the_second_screen_decides() {
        let windows = [
            window(TAKO, rect(1120., 335., 1200., 800.)),
            window(OTHER_APP, rect(0., -1440., 3440., 1440.)),
        ];
        assert_eq!(screen_of(&windows, OTHER_APP), Some(SECOND));
    }

    #[test]
    fn the_frontmost_window_of_the_app_decides() {
        let windows = [
            window(OTHER_APP, rect(100., 100., 600., 500.)),
            window(OTHER_APP, rect(0., -1440., 3440., 1440.)),
        ];
        assert_eq!(screen_of(&windows, OTHER_APP), Some(MAIN));
    }

    #[test]
    fn a_window_over_two_screens_counts_where_its_center_is() {
        let windows = [window(OTHER_APP, rect(100., -400., 600., 500.))];
        assert_eq!(screen_of(&windows, OTHER_APP), Some(SECOND));
    }

    #[test]
    fn a_menu_of_the_app_does_not_count() {
        let menu = AppWindow {
            layer: 101,
            ..window(OTHER_APP, rect(0., 0., 200., 300.))
        };
        assert_eq!(screen_of(&[menu], OTHER_APP), None);
    }

    #[test]
    fn an_app_with_no_window_gives_no_screen() {
        let windows = [window(TAKO, rect(0., 0., 1200., 800.))];
        assert_eq!(screen_of(&windows, OTHER_APP), None);
    }

    #[test]
    fn reads_a_window_as_macos_describes_it() {
        let bounds = rect(0., -1440., 3440., 1440.);
        let described = unsafe {
            CFDictionary::from_CFType_pairs(&[
                (
                    named(kCGWindowOwnerPID),
                    CFNumber::from(OTHER_APP).as_CFType(),
                ),
                (named(kCGWindowLayer), CFNumber::from(0).as_CFType()),
                (named(kCGWindowBounds), as_macos_writes(bounds).as_CFType()),
            ])
        };
        let read = app_window(&described).unwrap();
        assert_eq!((read.app, read.layer), (OTHER_APP, NORMAL_LAYER));
        assert_eq!(center(read.bounds).y, -720.);
    }

    fn named(name: CFStringRef) -> CFString {
        unsafe { CFString::wrap_under_get_rule(name) }
    }

    fn as_macos_writes(bounds: CGRect) -> CFDictionary<CFString, CFNumber> {
        CFDictionary::from_CFType_pairs(&[
            (CFString::new("X"), CFNumber::from(bounds.origin.x)),
            (CFString::new("Y"), CFNumber::from(bounds.origin.y)),
            (CFString::new("Width"), CFNumber::from(bounds.size.width)),
            (CFString::new("Height"), CFNumber::from(bounds.size.height)),
        ])
    }

    #[test]
    fn off_the_main_thread_there_is_no_answer() {
        let asked = std::thread::spawn(you_type_in);
        assert_eq!(asked.join().unwrap(), None);
    }
}
