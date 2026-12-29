use super::*;

struct Expected {
    list: &'static [&'static str],
    in_main: (u32, u32),
    in_tools: (u32, u32),
}

fn steps_through_the_problems(sample: &Sample, expected: &Expected, cx: &mut TestAppContext) {
    let project = sample.open(cx);
    let [_, (tools, _), (main, _)] = sample.files;
    project.press("shift-cmd-m", cx);
    let list = expected.list.iter().map(ToString::to_string).collect();
    project.wait_to_read(Some(list), cx, |editor, _| editor.problems_text());
    project.press("escape", cx);

    project.press("f8", cx);
    project.wait_to_be_at(main, expected.in_main, cx);
    project.wait_for_status("Problem 1 of 2", cx);
    project.press("f8", cx);
    project.wait_to_be_at(tools, expected.in_tools, cx);
    project.wait_for_status("Problem 2 of 2", cx);
    project.press("shift-f8", cx);
    project.wait_to_be_at(main, expected.in_main, cx);
    project.wait_for_status("Problem 1 of 2", cx);
}

#[gpui::test]
#[ignore = "needs rust-analyzer on your PATH"]
fn the_keys_step_through_the_problems_of_rust_analyzer(cx: &mut TestAppContext) {
    let expected = Expected {
        list: &[
            "2 in open files",
            "src/main.rs 1",
            "> 8 expected u32, found &'static str E0308",
            "src/tools.rs 1",
            "  8 expected u32, found &'static str E0308",
        ],
        in_main: (7, 4),
        in_tools: (7, 8),
    };
    steps_through_the_problems(&RUST, &expected, cx);
}

#[gpui::test]
#[ignore = "needs TypeScript 7 on your PATH"]
fn the_keys_step_through_the_problems_of_tsc(cx: &mut TestAppContext) {
    let expected = Expected {
        list: &[
            "2 in open files",
            "src/app.ts 1",
            "> 5 Type 'string' is not assignable to type 'number'. ts(2322)",
            "src/tools.ts 1",
            "  6 Type 'string' is not assignable to type 'number'. ts(2322)",
        ],
        in_main: (4, 13),
        in_tools: (5, 4),
    };
    steps_through_the_problems(&TYPESCRIPT, &expected, cx);
}
