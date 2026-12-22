mod address_box;

use gpui::{
    App, ClickEvent, ElementId, ImageCacheError, ImageSource, SharedString, SharedUri, Window,
};
use gpui_component::text::TextView;
use tako_terminal::address_to_open;

use self::address_box::address_box;

const NO_IMAGES_YET: &str = "messages don't show images yet";

pub fn markdown(id: impl Into<ElementId>, text: impl Into<SharedString>) -> TextView {
    TextView::markdown(id, text)
        .on_link_click(open_web_and_mail_links)
        .link_tooltip(address_box)
        .image_source(no_image)
}

fn no_image(_: &SharedUri) -> ImageSource {
    ImageSource::from(|_: &mut Window, _: &mut App| {
        Some(Err(ImageCacheError::Asset(NO_IMAGES_YET.into())))
    })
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
        Bounds, Context, Image, ImageFormat, InteractiveElement, IntoElement, Modifiers,
        MouseButton, ParentElement, Pixels, Render, Styled, TestAppContext, VisualTestContext, div,
        point, px,
    };

    use std::sync::Arc;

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

    const WEB_IMAGE: &str = "![A red dot](https://example.com/dot.png)";
    const DOT: &str = "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"8\" height=\"8\"/>";

    struct Drawn(fn(&'static str) -> TextView, &'static str);

    impl Render for Drawn {
        fn render(&mut self, _: &mut Window, _: &mut Context<Drawn>) -> impl IntoElement {
            div().flex().items_start().child(
                div()
                    .debug_selector(|| "message".to_string())
                    .child(self.0(self.1)),
            )
        }
    }

    fn as_a_message(text: &'static str) -> TextView {
        markdown("message", text)
    }

    fn as_the_library_does(text: &'static str) -> TextView {
        TextView::markdown("message", text)
    }

    fn at(address: &'static str) -> ImageSource {
        SharedUri::from(address).into()
    }

    fn inside_the_text(format: ImageFormat, bytes: &str) -> ImageSource {
        Arc::new(Image::from_bytes(format, bytes.into())).into()
    }

    fn every_kind_of_image() -> Vec<(&'static str, ImageSource)> {
        vec![
            (WEB_IMAGE, at("https://example.com/dot.png")),
            (
                "![A red dot](file:///tmp/dot.png)",
                at("file:///tmp/dot.png"),
            ),
            ("![A red dot](/tmp/dot.png)", at("/tmp/dot.png")),
            ("![A red dot](images/dot.svg)", at("images/dot.svg")),
            ("![A red dot](/tmp/dot.gif)", at("/tmp/dot.gif")),
            (
                "![A red dot](data:image/png,dot)",
                inside_the_text(ImageFormat::Png, "dot"),
            ),
            (
                "![A red dot](data:image/gif;base64,Z2lm)",
                inside_the_text(ImageFormat::Gif, "gif"),
            ),
            (
                "![A red dot](data:image/svg+xml;base64,PHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIHdpZHRoPSI4IiBoZWlnaHQ9IjgiLz4=)",
                inside_the_text(ImageFormat::Svg, DOT),
            ),
            (
                "<img src=\"https://example.com/tag.png\" alt=\"A red dot\">",
                at("https://example.com/tag.png"),
            ),
            (
                "<img src=\"data:image/png,tag\" alt=\"A red dot\">",
                inside_the_text(ImageFormat::Png, "tag"),
            ),
            (
                "[![A red dot](data:image/png,link)](https://example.com/a)",
                inside_the_text(ImageFormat::Png, "link"),
            ),
        ]
    }

    fn draw(
        view: fn(&'static str) -> TextView,
        text: &'static str,
        cx: &mut TestAppContext,
    ) -> Bounds<Pixels> {
        cx.update(|cx| {
            if !cx.has_global::<gpui_component::Theme>() {
                gpui_component::init(cx);
            }
        });
        let window = cx.add_window(|_, _| Drawn(view, text));
        let mut window = VisualTestContext::from_window(window.into(), cx);
        window.run_until_parked();
        window
            .debug_bounds("message")
            .expect("the message isn't on screen")
    }

    #[gpui::test]
    fn no_image_in_a_message_is_loaded(cx: &mut TestAppContext) {
        for (text, image) in every_kind_of_image() {
            draw(as_a_message, text, cx);
            assert!(!cx.read(|cx| image.is_asset_cached(cx)), "{text}");
            draw(as_the_library_does, text, cx);
            assert!(cx.read(|cx| image.is_asset_cached(cx)), "{text}");
        }
    }

    #[gpui::test]
    fn every_image_looks_like_one_that_cant_load(cx: &mut TestAppContext) {
        let broken = draw(as_the_library_does, WEB_IMAGE, cx);
        for (text, _) in every_kind_of_image() {
            assert_eq!(draw(as_a_message, text, cx), broken, "{text}");
        }
    }
}
