use tako_protocol::Takod;
use tako_protocol::language_server::{ColoredName, NameKind, TextPlace, TextSpan};

use super::language_server::{Shown, rust, typescript};
use super::renames::whole_net;
use super::symbols::{RETRY, RETRY_TEXT};
use super::*;
use crate::editor::language_server::line_details::setting::SEMANTIC_COLORS;

const COLORS: &str = "code-intelligence/159-semantic-colors";
const AT_THE_CALL: Position = Position {
    line: 14,
    character: 12,
};
const LESS_THAN_THE_LIBRARY_WAITS: Duration = Duration::from_millis(50);

fn named(text: &str, name: &str, kind: NameKind) -> Vec<ColoredName> {
    let is_part = |character: char| character.is_alphanumeric() || character == '_';
    let lines = (0..).zip(text.lines());
    lines
        .flat_map(|(line, text)| {
            let found = text.match_indices(name);
            let whole = found.filter(move |(start, _)| {
                let (before, after) = (&text[..*start], &text[start + name.len()..]);
                !before.ends_with(is_part) && !after.starts_with(is_part)
            });
            whole.map(move |(start, _)| ColoredName {
                span: TextSpan {
                    start: TextPlace {
                        line,
                        column: start as u32,
                    },
                    end: TextPlace {
                        line,
                        column: (start + name.len()) as u32,
                    },
                },
                kind,
            })
        })
        .collect()
}

fn all_named(text: &str, names: &[(&str, NameKind)]) -> Vec<ColoredName> {
    let found = names
        .iter()
        .flat_map(|(name, kind)| named(text, name, *kind));
    let mut found: Vec<_> = found.collect();
    found.sort_by_key(|name| name.span.start);
    found
}

fn colors_of_net(text: &str) -> Vec<ColoredName> {
    let names = [
        ("MAX_DELAY", NameKind::Constant),
        ("withRetry", NameKind::Function),
        ("fn", NameKind::Function),
        ("sleep", NameKind::Function),
        ("min", NameKind::Function),
        ("Promise", NameKind::Type),
        ("Math", NameKind::Type),
        ("Error", NameKind::Type),
    ];
    all_named(text, &names)
}

fn colors_of_retry() -> Vec<ColoredName> {
    let names = [
        ("MAX_DELAY", NameKind::Constant),
        ("Duration", NameKind::Type),
        ("Backoff", NameKind::Type),
        ("Exponential", NameKind::Type),
        ("u32", NameKind::Type),
        ("from_secs", NameKind::Function),
        ("delay", NameKind::Function),
        ("pow", NameKind::Function),
        ("min", NameKind::Function),
    ];
    all_named(RETRY_TEXT, &names)
}

impl Preview {
    fn turn_the_colors_on(&mut self) {
        let settings = self.takod.get_settings().expect("the sample has settings");
        let mut values = settings.values.as_object().cloned().unwrap_or_default();
        values.insert(SEMANTIC_COLORS.to_string(), json!("on"));
        self.takod.set_settings_file(values);
        let changed = json!({"keys": [[SEMANTIC_COLORS]]});
        self.takod
            .notify_app(method::SETTINGS_CHANGED, Some(changed));
        self.cx.run_until_parked();
        self.a_second_later();
    }

    fn open_with_colors(
        &mut self,
        (file, text): (&str, &str),
        line: u32,
        colors: Vec<ColoredName>,
        shown: &Shown,
    ) {
        self.files.write("sync-service", file, text.as_bytes());
        self.takod.set_colors(colors);
        self.open_text(file, line, shown);
        self.found_no_problems(file);
    }

    fn open_net_with_colors(&mut self) {
        let text = whole_net();
        let colors = colors_of_net(&text);
        self.open_with_colors((NET, &text), 16, colors, &typescript("running"));
    }

    fn open_retry_with_colors(&mut self) {
        let shown = rust("running");
        self.open_with_colors((RETRY, RETRY_TEXT), 2, colors_of_retry(), &shown);
    }
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn semantic_color_screens() {
    let preview = |name: &str, steps: &dyn Fn(&mut Preview)| {
        preview_editor(&format!("159-{name}"), COLORS, WINDOW, steps);
    };
    preview("off", &Preview::open_net_with_colors);
    preview("on", &|preview| {
        preview.open_net_with_colors();
        preview.turn_the_colors_on();
    });
    preview("rust-off", &Preview::open_retry_with_colors);
    preview("rust-on", &|preview| {
        preview.open_retry_with_colors();
        preview.turn_the_colors_on();
    });
    preview("right-after-a-key", &|preview| {
        preview.open_net_with_colors();
        preview.turn_the_colors_on();
        preview.type_text(AT_THE_CALL, "my.");
        preview.cx.advance_clock(LESS_THAN_THE_LIBRARY_WAITS);
        preview.cx.run_until_parked();
    });
    preview("a-moment-later", &|preview| {
        preview.open_net_with_colors();
        preview.turn_the_colors_on();
        let text = whole_net().replace("await sleep(", "await my.sleep(");
        preview.takod.set_colors(colors_of_net(&text));
        preview.type_text(AT_THE_CALL, "my.");
        preview.a_second_later();
    });
}
