use gpui::{ScrollDelta, ScrollEvent, point, px};

use super::*;

const LIST: &str = "completion-list";
const FAR_DOWN: &str = "completion-row-15";

struct Names {
    config: (&'static str, &'static str),
    names_file: &'static str,
    declare: fn(&str) -> String,
    main: (&'static str, &'static str),
    ready: &'static str,
    before: &'static str,
}

impl Names {
    fn open(&self, cx: &mut TestAppContext) -> Project {
        let names: String = (10..30)
            .map(|number| (self.declare)(&format!("wait{number}")))
            .collect();
        let files = [self.config, (self.names_file, names.as_str()), self.main];
        let project = Project::open(&files, cx);
        project.open_file(self.main.0, cx);
        project.start_the_server(cx);
        project.wait_for_status(self.ready, cx);
        project.press("down down down", cx);
        project
    }

    fn type_until_the_list_shows(&self, project: &Project, cx: &mut TestAppContext) {
        project.type_text(self.before, cx);
        project.type_text("wa", cx);
        wait_until("the list of names", cx, |cx| {
            let names = project.read(cx, |editor, cx| editor.names_text(cx));
            names.is_some_and(|names| names.len() == 20)
        });
    }
}

fn takes_names(names: &Names, cx: &mut TestAppContext) {
    let project = names.open(cx);
    names.type_until_the_list_shows(&project, cx);
    project.press("down enter", cx);
    let has_taken = |name: &str, cx: &mut TestAppContext| {
        let line = format!("{}{name}\n", names.before);
        assert!(project.text(cx).contains(&line), "{}", project.text(cx));
        let shown = project.read(cx, |editor, cx| editor.names_text(cx));
        assert_eq!(shown, None);
    };
    has_taken("wait11", cx);

    project.press("; enter", cx);
    names.type_until_the_list_shows(&project, cx);
    project.window.click("completion-row-2", cx);
    has_taken("wait12", cx);

    project.press("; enter", cx);
    names.type_until_the_list_shows(&project, cx);
    assert_eq!(project.window.bounds(FAR_DOWN, cx), None);
    scroll_to_the_end(&project, cx);
    let list = project.window.bounds(LIST, cx).unwrap();
    let row = project.window.bounds(FAR_DOWN, cx).unwrap();
    assert!(row.top() >= list.top() && row.bottom() <= list.bottom());
    project.window.click(FAR_DOWN, cx);
    has_taken("wait25", cx);
}

fn scroll_to_the_end(project: &Project, cx: &mut TestAppContext) {
    let position = project.window.bounds(LIST, cx).unwrap().center();
    let mut window = VisualTestContext::from_window(project.window.handle.into(), cx);
    window.simulate_event(ScrollEvent {
        position,
        delta: ScrollDelta::Pixels(point(px(0.), px(-1_000.))),
        ..ScrollEvent::default()
    });
    cx.run_until_parked();
}

#[gpui::test]
#[ignore = "needs rust-analyzer on your PATH"]
fn the_keys_and_the_mouse_take_names_from_rust_analyzer(cx: &mut TestAppContext) {
    let names = Names {
        config: ("Cargo.toml", CARGO),
        names_file: "src/names.rs",
        declare: |name| format!("pub fn {name}() {{}}\n"),
        main: ("src/main.rs", "mod names;\n\nfn main() {\n\n}\n"),
        ready: "No problems · cargo check is off",
        before: "names::",
    };
    takes_names(&names, cx);
}

#[gpui::test]
#[ignore = "needs TypeScript 7 on your PATH"]
fn the_keys_and_the_mouse_take_names_from_tsc(cx: &mut TestAppContext) {
    let names = Names {
        config: ("tsconfig.json", TSCONFIG),
        names_file: "src/names.ts",
        declare: |name| format!("export function {name}() {{}}\n"),
        main: ("src/app.ts", "import * as names from \"./names\";\n\n\n\n"),
        ready: "No problems",
        before: "names.",
    };
    takes_names(&names, cx);
}
