use gpui::{MouseButton, MouseDownEvent, MouseUpEvent, PlatformInput};
use tako_protocol::file::{FileWithText, LineWithText, TextFound, UnreadFolder};
use tako_protocol::language_server::TextPlace;
use tako_protocol::storage::RepoId;

use super::palette_stage::{CARD, LEFT, REPOS, RIGHT, Shown, Stage, preview_card, render_card};
use super::*;
use crate::editor::view::OpenInEditor;
use crate::palette::view::OnlyGroup;

const MOCKUP: &str = "code-intelligence/148-palette-text-search.png";
const SWITCHES_MIDDLE: f32 = 69.;
const MATCH_CASE: f32 = 60.;
const PATTERN: f32 = 235.;
const QUEUE: &str = "src/sync/queue.ts";
const QUEUE_TEXT: &str = "// Sends the batches.
import { withRetry } from '../lib/net'

export class Queue {
  constructor(private options: Options) {}

  private batches: Batch[] = []

  add(batch: Batch) {
    this.batches.push(batch)
  }

  async flush() {
    for (const batch of this.batches) {
      await this.send(batch)
    }
    this.batches = []
  }

  private async send(batch: Batch) {
    const push = this.options.push
    await withRetry(() => push(batch), this.options.tries)
  }
}
";

type Lines = &'static [(u32, &'static str)];

struct Look {
    typed: &'static str,
    clicks: &'static [f32],
    lit: &'static str,
    files: Vec<(&'static str, &'static str, Lines)>,
    has_unsaved_text: bool,
    searching: &'static [&'static str],
    failed: &'static [&'static str],
    cut_short: bool,
    place: Shown,
    act: fn(&mut Stage),
}

impl Look {
    fn typed(typed: &'static str) -> Look {
        Look {
            typed,
            clicks: &[],
            lit: typed,
            files: Vec::new(),
            has_unsaved_text: false,
            searching: &[],
            failed: &[],
            cut_short: false,
            place: Shown::OnlyOneGroup,
            act: |_| {},
        }
    }

    fn with_two_files() -> Look {
        Look {
            clicks: &[MATCH_CASE],
            files: vec![NET, (REPOS[0], QUEUE, &[])],
            has_unsaved_text: true,
            ..Look::typed("withRetry")
        }
    }

    fn found(&self, takod: &FakeTakod, root: &Path) -> TextFound {
        let files = self.files.iter().map(|(repo, path, lines)| FileWithText {
            folder: root.join(repo),
            path: PathBuf::from(path),
            repo: Some(RepoId(format!("github.com/acme/{repo}"))),
            matches: lines.iter().map(|line| self.line(*line)).collect(),
        });
        let failed = self.failed.iter().map(|name| UnreadFolder {
            folder: sample_folder(name),
            reason: "permission denied".to_string(),
        });
        TextFound {
            search: takod.newest_text_search(),
            files: files.collect(),
            searching: self.searching.iter().map(|name| root.join(name)).collect(),
            failed: failed.collect(),
            cut_short: self.cut_short,
            done: self.searching.is_empty(),
        }
    }

    fn line(&self, (number, text): (u32, &'static str)) -> LineWithText {
        let spans = text.match_indices(self.lit);
        let end_of = |start: usize, lit: &str| match text.rfind(')') {
            Some(last) if self.clicks.contains(&PATTERN) => last + 1,
            _ => start + lit.len(),
        };
        let spans = spans.map(|(start, lit)| start..end_of(start, lit));
        let at = TextPlace {
            line: number - 1,
            column: 0,
        };
        LineWithText::new(at, text.to_string(), spans)
    }
}

const NET: (&str, &str, Lines) = (
    "sync-service",
    "lib/net.ts",
    &[(6, "export async function withRetry<T>(")],
);

fn type_in_the_queue(stage: &mut Stage) {
    let path = stage.root.join(REPOS[0]).join(QUEUE);
    let folder = path.parent().expect("a file has a folder");
    fs::create_dir_all(folder).expect("can't make a sample folder");
    fs::write(&path, QUEUE_TEXT).expect("can't write a sample file");
    stage.change(|workspace, window, cx| {
        workspace.session_view().update(cx, |view, cx| {
            view.open_file(OpenInEditor { path, at: None }, window, cx)
        })
    });
    stage.change(|workspace, window, cx| {
        let editor = workspace.session_view().read(cx).editor().read(cx);
        let text = editor.shown_file().expect("no file is open").text.clone();
        text.update(cx, |text, cx| text.insert("/", window, cx));
    });
}

fn click_a_switch(stage: &mut Stage, left: f32) {
    stage.picture();
    let position = gpui::point(px(CARD.0 + left), px(CARD.1 + SWITCHES_MIDDLE));
    stage.send(PlatformInput::MouseDown(MouseDownEvent {
        position,
        button: MouseButton::Left,
        click_count: 1,
        ..MouseDownEvent::default()
    }));
    stage.send(PlatformInput::MouseUp(MouseUpEvent {
        position,
        button: MouseButton::Left,
        click_count: 1,
        ..MouseUpEvent::default()
    }));
}

fn render_look(mode: ThemeMode, look: &Look) -> Picture {
    let mut stage = Stage::start(mode, look.place);
    if look.has_unsaved_text {
        type_in_the_queue(&mut stage);
    }
    stage.open_the_palette(look.place, OnlyGroup::Text);
    for left in look.clicks {
        click_a_switch(&mut stage, *left);
    }
    stage.write(look.typed);
    if !look.files.is_empty() || !look.searching.is_empty() || look.lit != look.typed {
        let found = look.found(&stage.takod, &stage.root);
        stage.takod.tell_text_found(found);
    } else if !look.typed.is_empty() {
        stage.takod.find_text(Vec::new());
    }
    stage.cx.run_until_parked();
    (look.act)(&mut stage);
    stage.picture()
}

fn preview(name: &str, drawn: (f32, f32), height: f32, look: &Look) {
    preview_card(name, MOCKUP, drawn, height, |mode| render_look(mode, look));
}

fn render_only(name: &str, height: f32, look: &Look) {
    render_card(name, height, |mode| render_look(mode, look));
}

fn results() -> Look {
    Look {
        files: vec![
            NET,
            (REPOS[0], QUEUE, &[]),
            (
                REPOS[0],
                "test/net.test.ts",
                &[(9, "const send = () => withRetry(push, 3)")],
            ),
            (
                REPOS[0],
                "docs/sync.md",
                &[(31, "`withRetry` tries a call three times.")],
            ),
        ],
        ..Look::with_two_files()
    }
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn text_search_screens() {
    preview("148-text-results", (LEFT, 148.), 480., &results());
    let limit = Look {
        files: vec![
            (
                "web",
                "src/api/client.ts",
                &[
                    (1, "import { fetchJson } from './fetch'"),
                    (8, "const reply = await fetch(url, options)"),
                    (19, "return fetchJson<Session[]>('/sessions')"),
                    (27, "await fetch(url, { method: 'DELETE' })"),
                ],
            ),
            (
                "web",
                "src/api/fetch.ts",
                &[
                    (3, "export async function fetchJson<T>(path: string) {"),
                    (4, "const reply = await fetch(base + path)"),
                ],
            ),
        ],
        cut_short: true,
        ..Look::typed("fetch")
    };
    preview("148-text-limit", (RIGHT, 148.), 480., &limit);
    let searching = Look {
        searching: &["web", "api"],
        ..Look::with_two_files()
    };
    preview("148-text-searching", (LEFT, 678.), 390., &searching);
    let cant_read = Look {
        failed: &["api"],
        ..Look::with_two_files()
    };
    preview("148-text-cant-read", (RIGHT, 678.), 390., &cant_read);
    preview("148-text-empty", (LEFT, 1118.), 262., &Look::typed(""));
    preview(
        "148-text-no-match",
        (RIGHT, 1118.),
        262.,
        &Look::typed("withRety"),
    );
    let pattern = Look {
        clicks: &[PATTERN],
        lit: "sleep(",
        files: vec![
            (
                REPOS[0],
                "lib/net.ts",
                &[(15, "await sleep(Math.min(200 * 2 ** i, MAX_DELAY))")],
            ),
            (REPOS[0], "lib/poll.ts", &[(22, "await sleep(interval)")]),
        ],
        ..Look::typed(r"sleep\(.+\)")
    };
    preview("148-text-pattern", (LEFT, 1430.), 326., &pattern);
    let wrong = Look {
        clicks: &[PATTERN],
        ..Look::typed("withRetry(")
    };
    preview("148-text-wrong-pattern", (RIGHT, 1430.), 326., &wrong);
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn text_search_screens_with_no_mockup() {
    let in_the_palette = Look {
        place: Shown::EveryGroup,
        cut_short: true,
        ..results()
    };
    render_only("text-in-the-palette", 640., &in_the_palette);
    let in_the_panel = Look {
        place: Shown::Panel,
        ..results()
    };
    render_only("text-in-the-panel", 480., &in_the_panel);
    let without_a_session = Look {
        place: Shown::WithoutASession,
        ..Look::typed("")
    };
    render_only("text-without-a-session", 300., &without_a_session);
    let nothing_yet = Look {
        searching: &REPOS,
        ..Look::typed("withRetry")
    };
    render_only("text-nothing-yet", 300., &nothing_yet);
    let none_and_a_failure = Look {
        failed: &["api"],
        searching: &[],
        lit: "",
        ..Look::typed("withRetry")
    };
    render_only("text-none-and-cant-read", 300., &none_and_a_failure);
    let takod_down = Look {
        act: Stage::lose_takod,
        ..results()
    };
    render_only("text-takod-down", 300., &takod_down);
    let failed = Look {
        act: |stage| {
            let error = RpcError::new(tako_protocol::code::INTERNAL_ERROR, "a sample error");
            stage.takod.fail_with(method::FILE_SEARCH_TEXT, error);
            stage.write("fetchJson");
        },
        ..Look::typed("fetch")
    };
    render_only("text-search-fails", 300., &failed);
    let many = Look {
        files: (0..12).map(|_| NET).collect(),
        ..Look::typed("withRetry")
    };
    render_only("text-scrolls", 640., &many);
}
