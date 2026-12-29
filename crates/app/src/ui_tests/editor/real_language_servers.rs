use std::env;
use std::fmt::Debug;

use gpui::{Bounds, Modifiers, Pixels};

use super::*;
use crate::real_takod::RealTakod;
use crate::ui_tests::real_window::{RealWindow, wait_until};

mod completion;
mod places;
mod problems;
mod symbols;

struct Project {
    _takod: RealTakod,
    folder: PathBuf,
    window: RealWindow,
}

impl Project {
    fn open(files: &[(&str, &str)], cx: &mut TestAppContext) -> Project {
        let takod = RealTakod::start_with(|_, config| {
            config.agent_env.launch_path = env::var_os("PATH").unwrap();
        });
        let folder = takod.folder("api").canonicalize().unwrap();
        for (path, text) in files {
            let path = folder.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        let session = takod.open_session(folder.clone());
        let window = RealWindow::open(&takod, session, cx);
        Project {
            _takod: takod,
            folder,
            window,
        }
    }

    fn open_file(&self, path: &str, cx: &mut TestAppContext) {
        let path = self.folder.join(path);
        wait_until("the file is open", cx, |cx| {
            let file = OpenInEditor {
                path: path.clone(),
                at: None,
            };
            self.window
                .handle
                .update(cx, |workspace, window, cx| {
                    let view = workspace.session_view();
                    view.update(cx, |view, cx| view.open_file(file, window, cx))
                })
                .unwrap();
            cx.run_until_parked();
            self.shown_path(cx).is_some_and(|shown| shown == path)
        });
    }

    fn start_the_server(&self, cx: &mut TestAppContext) {
        self.window.click("language-server-button", cx);
        self.window.click("save-choice", cx);
    }

    fn read<T>(&self, cx: &mut TestAppContext, read: impl FnOnce(&EditorView, &App) -> T) -> T {
        self.window
            .handle
            .read_with(cx, |workspace, cx| {
                let editor = workspace.session_view().read(cx).editor();
                read(editor.read(cx), cx)
            })
            .unwrap()
    }

    #[track_caller]
    fn wait_to_read<T: Debug + PartialEq>(
        &self,
        expected: T,
        cx: &mut TestAppContext,
        read: impl Fn(&EditorView, &App) -> T,
    ) {
        let expected_text = format!("{expected:#?}");
        let mut last = None;
        wait_until(&expected_text, cx, |cx| {
            let now = self.read(cx, &read);
            let is_it = now == expected;
            if last.as_ref() != Some(&now) {
                eprintln!("shows {now:?}");
                last = Some(now);
            }
            is_it
        });
    }

    #[track_caller]
    fn wait_for_status(&self, status: &str, cx: &mut TestAppContext) {
        self.wait_to_read(Some(status.to_string()), cx, |editor, cx| {
            editor.status_text(cx)
        });
    }

    #[track_caller]
    fn wait_to_be_at(&self, path: &str, caret: (u32, u32), cx: &mut TestAppContext) {
        let expected = Some((self.folder.join(path), caret));
        self.wait_to_read(expected, cx, |editor, cx| {
            let file = editor.shown_file()?;
            let caret = file.text.read(cx).cursor_position();
            Some((file.key.path.clone(), (caret.line, caret.character)))
        });
    }

    fn shown_path(&self, cx: &mut TestAppContext) -> Option<PathBuf> {
        self.read(cx, |editor, _| Some(editor.shown_file()?.key.path.clone()))
    }

    fn text(&self, cx: &mut TestAppContext) -> String {
        self.read(cx, |editor, cx| {
            let file = editor.shown_file().unwrap();
            file.text.read(cx).text().to_string()
        })
    }

    fn press(&self, keys: &str, cx: &mut TestAppContext) {
        cx.simulate_keystrokes(self.window.handle.into(), keys);
        cx.run_until_parked();
    }

    fn type_text(&self, text: &str, cx: &mut TestAppContext) {
        cx.simulate_input(self.window.handle.into(), text);
        cx.run_until_parked();
    }

    fn click_text(&self, text: &str, modifiers: Modifiers, cx: &mut TestAppContext) {
        let place = self.bounds_of(text, cx).center();
        let mut window = VisualTestContext::from_window(self.window.handle.into(), cx);
        window.simulate_click(place, modifiers);
        cx.run_until_parked();
    }

    fn bounds_of(&self, text: &str, cx: &mut TestAppContext) -> Bounds<Pixels> {
        let start = self.text(cx).find(text).unwrap();
        self.read(cx, |editor, cx| {
            let state = editor.shown_file().unwrap().text.read(cx);
            state.range_to_bounds(&(start..start + text.len())).unwrap()
        })
    }
}

struct Sample {
    files: [(&'static str, &'static str); 3],
}

impl Sample {
    fn open(&self, cx: &mut TestAppContext) -> Project {
        let [_, (tools, _), (main, _)] = self.files;
        let project = Project::open(&self.files, cx);
        project.open_file(tools, cx);
        project.start_the_server(cx);
        project.wait_for_status("1 problem", cx);
        project.open_file(main, cx);
        project.wait_for_status("2 problems", cx);
        project
    }
}

const CARGO: &str = "[package]\nname = \"example\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";
const TSCONFIG: &str = "{ \"include\": [\"src\"] }\n";

const RUST: Sample = Sample {
    files: [
        ("Cargo.toml", CARGO),
        (
            "src/tools.rs",
            r#"pub struct Queue {
    pub size: u32,
}

impl Queue {
    pub fn flush(&self) -> u32 {
        delay();
        "no"
    }
}

pub fn delay() {}
"#,
        ),
        (
            "src/main.rs",
            r#"mod tools;

fn main() {
    tools::delay();
}

fn size() -> u32 {
    "no"
}
"#,
        ),
    ],
};

const TYPESCRIPT: Sample = Sample {
    files: [
        ("tsconfig.json", TSCONFIG),
        (
            "src/tools.ts",
            r#"export class Queue {
  size = 1;

  flush(): number {
    delay();
    return "no";
  }
}

export function delay() {}
"#,
        ),
        (
            "src/app.ts",
            r#"import { delay } from "./tools";

delay();

export const size: number = "no";
"#,
        ),
    ],
};
