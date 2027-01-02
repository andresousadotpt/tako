use objc2::runtime::AnyObject;
use objc2::{AllocAnyThread, rc::Retained};
use objc2_app_kit::{
    NSAttributedStringNSStringDrawing, NSBaselineOffsetAttributeName, NSColor, NSFont,
    NSFontAttributeName, NSForegroundColorAttributeName, NSKernAttributeName,
    NSMutableParagraphStyle, NSParagraphStyleAttributeName, NSTextAlignment, NSTextTab,
};
use objc2_foundation::{
    NSArray, NSAttributedString, NSDictionary, NSMutableAttributedString, NSNumber, NSRange,
    NSString,
};

const DOT: &str = "●";
const AFTER_A_DOT: &str = "  ";
const DOT_SIZE: f64 = 8.;
const DOT_OVER_THE_BASELINE: f64 = 1.5;
const BETWEEN_DOTS: f64 = 3.;
const TITLE_TO_ASIDE: f64 = 28.;
const NARROWEST: f64 = 260.;
const THE_MENUS_OWN_SIZE: f64 = 0.;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dot {
    NeedsYou,
    Works,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Line<'a> {
    pub dot: Option<Dot>,
    pub title: &'a str,
    pub aside: Option<&'a str>,
}

pub fn lines(lines: &[Line<'_>]) -> Vec<Retained<NSAttributedString>> {
    let widest = lines.iter().map(width).fold(NARROWEST, f64::max);
    let style = ends_at(widest);
    lines.iter().map(|line| drawn(line, &style)).collect()
}

pub fn dots(working: usize, needs_you: bool) -> Retained<NSAttributedString> {
    let text = NSMutableAttributedString::new();
    for _ in 0..working {
        text.appendAttributedString(&a_dot(&NSColor::labelColor()));
    }
    if needs_you {
        text.appendAttributedString(&a_dot(&color_of(Dot::NeedsYou)));
    }
    let gap = NSNumber::new_f64(BETWEEN_DOTS);
    set(&text, unsafe { NSKernAttributeName }, &gap);
    Retained::into_super(text)
}

fn width(line: &Line<'_>) -> f64 {
    let title = start_of(line).size().width;
    match line.aside {
        Some(aside) => title + TITLE_TO_ASIDE + gray(aside).size().width,
        None => title,
    }
}

fn drawn(line: &Line<'_>, style: &NSMutableParagraphStyle) -> Retained<NSAttributedString> {
    let text = start_of(line);
    if let Some(aside) = line.aside {
        text.appendAttributedString(&in_the_menus_font("\t"));
        text.appendAttributedString(&gray(aside));
    }
    set(&text, unsafe { NSParagraphStyleAttributeName }, style);
    Retained::into_super(text)
}

fn start_of(line: &Line<'_>) -> Retained<NSMutableAttributedString> {
    let text = NSMutableAttributedString::new();
    if let Some(dot) = line.dot {
        text.appendAttributedString(&a_dot(&color_of(dot)));
        text.appendAttributedString(&in_the_menus_font(AFTER_A_DOT));
    }
    text.appendAttributedString(&in_the_menus_font(line.title));
    text
}

fn ends_at(widest: f64) -> Retained<NSMutableParagraphStyle> {
    let options = NSDictionary::new();
    let tab = unsafe {
        NSTextTab::initWithTextAlignment_location_options(
            NSTextTab::alloc(),
            NSTextAlignment::Right,
            widest,
            &options,
        )
    };
    let style = NSMutableParagraphStyle::new();
    style.setTabStops(Some(&NSArray::from_retained_slice(&[tab])));
    style
}

fn color_of(dot: Dot) -> Retained<NSColor> {
    match dot {
        Dot::NeedsYou => NSColor::systemOrangeColor(),
        Dot::Works => NSColor::systemBlueColor(),
    }
}

fn a_dot(color: &NSColor) -> Retained<NSMutableAttributedString> {
    let text = written(DOT);
    let font = NSFont::menuFontOfSize(DOT_SIZE);
    set(&text, unsafe { NSFontAttributeName }, &font);
    let raised = NSNumber::new_f64(DOT_OVER_THE_BASELINE);
    set(&text, unsafe { NSBaselineOffsetAttributeName }, &raised);
    set(&text, unsafe { NSForegroundColorAttributeName }, color);
    text
}

fn gray(text: &str) -> Retained<NSMutableAttributedString> {
    let text = in_the_menus_font(text);
    let color = NSColor::secondaryLabelColor();
    set(&text, unsafe { NSForegroundColorAttributeName }, &color);
    text
}

fn in_the_menus_font(text: &str) -> Retained<NSMutableAttributedString> {
    let text = written(text);
    let font = NSFont::menuFontOfSize(THE_MENUS_OWN_SIZE);
    set(&text, unsafe { NSFontAttributeName }, &font);
    text
}

fn written(text: &str) -> Retained<NSMutableAttributedString> {
    let text = NSString::from_str(text);
    NSMutableAttributedString::initWithString(NSMutableAttributedString::alloc(), &text)
}

fn set(text: &NSMutableAttributedString, name: &NSString, value: &AnyObject) {
    let all = NSRange::new(0, text.length());
    unsafe { text.addAttribute_value_range(name, value, all) };
}

#[cfg(test)]
mod tests {
    use super::*;

    const STUCK: Line<'_> = Line {
        dot: Some(Dot::NeedsYou),
        title: "fix-ci is stuck",
        aside: Some("Bot"),
    };

    fn plain(text: &NSAttributedString) -> String {
        text.string().to_string()
    }

    #[test]
    fn a_line_has_its_dot_first_and_its_gray_text_after_a_tab() {
        let more = Line {
            dot: None,
            title: "2 more…",
            aside: None,
        };
        let drawn = lines(&[STUCK, more]);
        let drawn: Vec<String> = drawn.iter().map(|line| plain(line)).collect();
        assert_eq!(drawn, ["●  fix-ci is stuck\tBot", "2 more…"]);
    }

    #[test]
    fn every_line_ends_where_the_widest_one_does() {
        let long = Line {
            title: "Why does the cache of the upload queue stay cold for an hour?",
            ..STUCK
        };
        let widths = |all: &[Line<'_>]| -> Vec<f64> {
            lines(all).iter().map(|line| line.size().width).collect()
        };
        let alone = widths(&[STUCK]);
        let both = widths(&[STUCK, long]);
        assert!(both[0] > alone[0]);
        assert!((both[0] - both[1]).abs() < 1.);
    }

    #[test]
    fn there_is_a_dot_for_each_that_works_and_one_more_when_something_needs_you() {
        assert_eq!(plain(&dots(0, false)), "");
        assert_eq!(plain(&dots(2, false)), "●●");
        assert_eq!(plain(&dots(2, true)), "●●●");
    }
}
