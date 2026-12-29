use super::*;

struct Expected {
    call: &'static str,
    uses: &'static [&'static str],
    second_use: (&'static str, (u32, u32)),
    definition: (&'static str, (u32, u32)),
}

fn finds_uses_and_the_definition(sample: &Sample, expected: &Expected, cx: &mut TestAppContext) {
    let project = sample.open(cx);
    let (main, _) = sample.files[2];
    project.click_text(expected.call, Modifiers::none(), cx);
    project.press("shift-f12", cx);
    let uses = expected.uses.iter().map(ToString::to_string).collect();
    project.wait_to_read(Some(uses), cx, |editor, _| editor.list_text());
    project.press("down enter", cx);
    let (file, caret) = expected.second_use;
    project.wait_to_be_at(file, caret, cx);

    project.press("escape", cx);
    project.open_file(main, cx);
    let cmd = cx.update(|cx| Modifiers::secondary_key(cx));
    project.click_text(expected.call, cmd, cx);
    let (file, caret) = expected.definition;
    project.wait_to_be_at(file, caret, cx);
}

#[gpui::test]
#[ignore = "needs rust-analyzer on your PATH"]
fn rust_analyzer_finds_uses_and_the_definition(cx: &mut TestAppContext) {
    let expected = Expected {
        call: "delay();",
        uses: &[
            "Uses of delay, 2 in 2 files",
            "src/main.rs 1",
            "> 4 tools::delay();",
            "src/tools.rs 1",
            "  7 delay();",
        ],
        second_use: ("src/tools.rs", (6, 8)),
        definition: ("src/tools.rs", (11, 7)),
    };
    finds_uses_and_the_definition(&RUST, &expected, cx);
}

#[gpui::test]
#[ignore = "needs TypeScript 7 on your PATH"]
fn tsc_finds_uses_and_the_definition(cx: &mut TestAppContext) {
    let expected = Expected {
        call: "delay();",
        uses: &[
            "Uses of delay, 3 in 2 files",
            "src/app.ts 2",
            "> 1 import { delay } from \"./tools\";",
            "  3 delay();",
            "src/tools.ts 1",
            "  5 delay();",
        ],
        second_use: ("src/app.ts", (2, 0)),
        definition: ("src/tools.ts", (9, 16)),
    };
    finds_uses_and_the_definition(&TYPESCRIPT, &expected, cx);
}
