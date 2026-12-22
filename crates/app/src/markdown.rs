use gpui::{App, ClickEvent, ElementId, SharedString, Window};
use gpui_component::text::TextView;
use tako_terminal::address_to_open;

pub fn markdown(id: impl Into<ElementId>, text: impl Into<SharedString>) -> TextView {
    TextView::markdown(id, text).on_link_click(open_web_and_mail_links)
}

fn open_web_and_mail_links(
    address: &SharedString,
    click: &ClickEvent,
    _: &mut Window,
    cx: &mut App,
) {
    let opens_links = click.standard_click() || click.is_middle_click();
    if let Some(address) = opens_links.then(|| address_to_open(address)).flatten() {
        cx.open_url(&address);
    }
}

#[cfg(test)]
mod tests {
    use gpui::{
        Context, IntoElement, Modifiers, MouseButton, ParentElement, Render, Styled,
        TestAppContext, VisualTestContext, div, point, px,
    };

    use super::*;

    const ON_THE_LINK: (f32, f32) = (6., 8.);

    struct Message(&'static str);

    impl Render for Message {
        fn render(&mut self, _: &mut Window, _: &mut Context<Message>) -> impl IntoElement {
            div()
                .w(px(400.))
                .child(markdown("message", self.0).selectable(true))
        }
    }

    fn opened_by(
        button: MouseButton,
        text: &'static str,
        cx: &mut TestAppContext,
    ) -> Option<String> {
        cx.update(|cx| {
            if !cx.has_global::<gpui_component::Theme>() {
                gpui_component::init(cx);
            }
            cx.open_url("");
        });
        let window = cx.add_window(|_, _| Message(text));
        let mut window = VisualTestContext::from_window(window.into(), cx);
        let place = point(px(ON_THE_LINK.0), px(ON_THE_LINK.1));
        window.run_until_parked();
        window.simulate_mouse_down(place, button, Modifiers::default());
        window.simulate_mouse_up(place, button, Modifiers::default());
        window.opened_url().filter(|address| !address.is_empty())
    }

    const WEB_AND_MAIL: [(&str, &str); 9] = [
        ("[report](https://example.com/a)", "https://example.com/a"),
        ("[report](http://example.com/a)", "http://example.com/a"),
        ("[report](mailto:me@example.com)", "mailto:me@example.com"),
        ("<https://example.com/a>", "https://example.com/a"),
        ("https://example.com/a", "https://example.com/a"),
        (
            "<a href=\"https://example.com/a\">report</a>",
            "https://example.com/a",
        ),
        (
            "[![report](https://example.com/a.png)](https://example.com/a)",
            "https://example.com/a",
        ),
        (
            "[report](https://bank.example@example.com/a)",
            "https://example.com/a",
        ),
        (
            "[report](https://b\u{fc}cher.example/)",
            "https://xn--bcher-kva.example/",
        ),
    ];

    const EVERYTHING_ELSE: [&str; 11] = [
        "[report](file:///Applications/Example.app)",
        "[report](javascript:alert%281%29)",
        "[report](ssh://example.com)",
        "[report](tako://open)",
        "[report](/Applications/Example.app)",
        "[report](lib/net.ts)",
        "[report](https://example.com/%0a&#10;b)",
        "[report][1]\n\n[1]: file:///Applications/Example.app",
        "<ssh://example.com/report>",
        "<a href=\"file:///Applications/Example.app\">report</a>",
        "[![report](https://example.com/a.png)](file:///Applications/Example.app)",
    ];

    #[gpui::test]
    fn web_and_mail_links_open_at_their_real_address(cx: &mut TestAppContext) {
        for (text, address) in WEB_AND_MAIL {
            for button in [MouseButton::Left, MouseButton::Middle] {
                assert_eq!(
                    opened_by(button, text, cx).as_deref(),
                    Some(address),
                    "{text}"
                );
            }
        }
    }

    #[gpui::test]
    fn no_other_link_opens(cx: &mut TestAppContext) {
        for text in EVERYTHING_ELSE {
            for button in [MouseButton::Left, MouseButton::Middle] {
                assert_eq!(opened_by(button, text, cx), None, "{text}");
            }
        }
    }

    #[gpui::test]
    fn a_right_click_opens_nothing(cx: &mut TestAppContext) {
        for (text, _) in WEB_AND_MAIL {
            assert_eq!(opened_by(MouseButton::Right, text, cx), None, "{text}");
        }
    }

    #[gpui::test]
    fn the_keyboard_opens_only_web_and_mail_links(cx: &mut TestAppContext) {
        let window = cx.add_empty_window();
        let mut press_enter_on = |address: &'static str| {
            window.update(|window, cx| {
                let enter = ClickEvent::Keyboard(Default::default());
                open_web_and_mail_links(&address.into(), &enter, window, cx);
            });
            window.opened_url()
        };
        assert_eq!(press_enter_on("file:///Applications/Example.app"), None);
        assert_eq!(press_enter_on("ssh://example.com"), None);
        let opened = press_enter_on("https://example.com/a");
        assert_eq!(opened.as_deref(), Some("https://example.com/a"));
    }
}
