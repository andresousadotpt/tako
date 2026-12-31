mod address_box;

use std::ops::Range;
use std::panic::catch_unwind;

use ::markdown::mdast::Node;
use ::markdown::{ParseOptions, to_mdast};
use gpui::{
    App, ClickEvent, ElementId, ImageCacheError, ImageSource, Pixels, SharedString, SharedUri,
    StyleRefinement, Styled, Window, rems, transparent_black,
};
use gpui_component::text::{TextView, TextViewStyle};
use tako_terminal::address_to_open;

use self::address_box::address_box;
use crate::theme::type_scale::TextRole;

const CODE_IN_BRACKETS: &str = "[`";
const NO_IMAGES_YET: &str = "messages don't show images yet";

pub fn markdown(id: impl Into<ElementId>, text: impl Into<SharedString>) -> TextView {
    TextView::markdown(id, text)
        .on_link_click(open_web_and_mail_links)
        .link_tooltip(address_box)
        .image_source(no_image)
}

pub fn in_a_card(text: TextView, style: TextViewStyle) -> TextView {
    text.style(style.paragraph_gap(rems(0.375)))
        .code_block_actions(|_, _, _| gpui::Empty)
}

pub fn code_in_a_card(size: Pixels, cx: &App) -> StyleRefinement {
    StyleRefinement::default()
        .bg(transparent_black())
        .p_0()
        .border_0()
        .rounded_none()
        .font_family(TextRole::Mono.font(cx).family)
        .text_size(size)
}

pub fn first_part_without_marks(text: &str) -> String {
    let Some(document) = parsed(text) else {
        return on_one_line(text);
    };
    let mut parts = document
        .children()
        .into_iter()
        .flatten()
        .map(|part| on_one_line(&words_in(part)));
    parts.find(|part| !part.is_empty()).unwrap_or_default()
}

pub fn without_brackets_of_dead_links(text: &str) -> String {
    let document = text.contains(CODE_IN_BRACKETS).then(|| parsed(text));
    let Some(document) = document.flatten() else {
        return text.to_string();
    };
    let mut kept = String::with_capacity(text.len());
    let mut copied = 0;
    for code in code_outside_links(&document) {
        let (before, after) = (&text[copied..code.start], &text[code.end..]);
        let Some((before, link)) = before.strip_suffix('[').zip(end_of_a_link(after)) else {
            continue;
        };
        kept.push_str(before);
        kept.push_str(&text[code.clone()]);
        copied = code.end + link;
    }
    kept.push_str(&text[copied..]);
    kept
}

fn end_of_a_link(after_the_name: &str) -> Option<usize> {
    let after = after_the_name.strip_prefix(']')?;
    let target = after.strip_prefix('[').and_then(|target| target.find(']'));
    Some(target.map_or(1, |target| target + 3))
}

fn code_outside_links(node: &Node) -> Vec<Range<usize>> {
    match (node, node.children()) {
        (Node::Link(_) | Node::LinkReference(_), _) => Vec::new(),
        (Node::InlineCode(code), _) => {
            let place = code.position.iter();
            place.map(|at| at.start.offset..at.end.offset).collect()
        }
        (_, children) => children
            .into_iter()
            .flatten()
            .flat_map(code_outside_links)
            .collect(),
    }
}

fn parsed(text: &str) -> Option<Node> {
    catch_unwind(|| to_mdast(text, &ParseOptions::gfm()))
        .ok()?
        .ok()
}

fn words_in(node: &Node) -> String {
    match (node, node.children()) {
        (Node::Break(_), _) => " ".to_string(),
        (_, Some(children)) => children.iter().map(words_in).collect(),
        (_, None) => node.to_string(),
    }
}

fn on_one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn no_image(_: &SharedUri) -> ImageSource {
    ImageSource::from(|_: &mut Window, _: &mut App| {
        Some(Err(ImageCacheError::Asset(NO_IMAGES_YET.into())))
    })
}

pub fn open_web_and_mail_links(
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

    #[test]
    fn the_first_part_has_no_marks() {
        for (text, expected) in [
            ("Waits.", "Waits."),
            (
                "Makes a [`Duration`](https://example.com/a) from\n**whole** _seconds_.\n\nMore.",
                "Makes a Duration from whole seconds.",
            ),
            (
                "Holds a `Vec<T>` and `*const T`.",
                "Holds a Vec<T> and *const T.",
            ),
            ("Waits.  \nThen runs.", "Waits. Then runs."),
            ("# Examples\n\nMore.", "Examples"),
            ("```rust\nlet a = 1;\na\n```", "let a = 1; a"),
            (
                "![A red dot](https://example.com/dot.png)\n\nText.",
                "Text.",
            ),
            ("", ""),
        ] {
            assert_eq!(first_part_without_marks(text), expected, "{text}");
        }
    }

    #[test]
    fn a_link_that_goes_nowhere_loses_its_brackets() {
        for (text, expected) in [
            ("Like [`Timer`], é [`a`][crate::a].", "Like `Timer`, é `a`."),
            ("- **See [`Timer`]**", "- **See `Timer`**"),
            (
                "[`Timer`](https://example.com)",
                "[`Timer`](https://example.com)",
            ),
            (
                "[`Timer`]\n\n[`Timer`]: https://example.com",
                "[`Timer`]\n\n[`Timer`]: https://example.com",
            ),
            ("```\n[`Timer`]\n```", "```\n[`Timer`]\n```"),
            ("Takes [0, 1] and `[a]`.", "Takes [0, 1] and `[a]`."),
            ("", ""),
        ] {
            assert_eq!(without_brackets_of_dead_links(text), expected, "{text}");
        }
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
