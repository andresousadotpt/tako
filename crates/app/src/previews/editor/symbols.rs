use tako_protocol::language_server::{FileSymbol, SymbolKind, TextPlace, TextSpan};

use super::language_server::{rust, typescript};
use super::*;

const SYMBOLS: &str = "code-intelligence/143-symbols-in-the-file";
const FOLDS: &str = "code-intelligence/144-same-symbol-and-folding";
pub(super) const QUEUE: &str = "src/sync/queue.ts";
pub(super) const QUEUE_TEXT: &str = r#"import { push, type Batch } from './client'
import { withRetry } from '../lib/net'

export interface QueueOptions {
  tries: number
  maxItems: number
}

export class SyncQueue {
  private items: Batch[] = []

  constructor(private options: QueueOptions) {}

  add(batch: Batch) {
    if (this.isFull()) throw new Error('The queue is full')
    this.items.push(batch)
  }

  async flush() {
    const batches = this.items.splice(0)
    for (const batch of batches) {
      await withRetry(() => push(batch), this.options.tries)
    }
  }

  private isFull() {
    return this.items.length >= this.options.maxItems
  }
}
"#;
const WORDS: &str = "src/i18n/en.ts";
const WORDS_TEXT: &str = "export * from './sync'\nexport * from './notes'\n";
pub(super) const RETRY: &str = "src/retry.rs";
pub(super) const RETRY_TEXT: &str = r#"use std::time::Duration;

const MAX_DELAY: Duration = Duration::from_secs(5);

pub trait Backoff {
    fn delay(&self, attempt: u32) -> Duration;
}

pub struct Exponential {
    pub base: Duration,
}

impl Backoff for Exponential {
    fn delay(&self, attempt: u32) -> Duration {
        let wait = self.base * 2u32.pow(attempt);
        wait.min(MAX_DELAY)
    }
}
"#;
const SYNC_BANNER: &str = "src/components/RetryBanner.tsx";
const SYNC_BANNER_TEXT: &str = r#"export function SyncBanner({ batch }: Props) {
  function useRetryState() {
    function subscribeToTheQueue() {
      queue.subscribe({
        onError: (error) => {
          if (error.code === 429) {
            setState("waiting")
            return
          }
          setState("failed")
        },
      })
    }
  }
}
"#;
const NEXT_TO_LINE_14: (f32, f32) = (895., 415.);

fn named(
    text: &str,
    (name, kind): (&str, SymbolKind),
    (first, last): (u32, u32),
    children: Vec<FileSymbol>,
) -> FileSymbol {
    let line = |number: u32| text.lines().nth(number as usize - 1).expect("no such line");
    let place = |number: u32, column: usize| TextPlace {
        line: number - 1,
        column: column as u32,
    };
    FileSymbol {
        name: name.to_string(),
        kind,
        span: TextSpan {
            start: place(first, 0),
            end: place(last, line(last).len()),
        },
        at: place(first, line(first).find(name).expect("no such name")),
        children,
    }
}

pub(super) fn queue_symbols() -> Vec<FileSymbol> {
    use SymbolKind::{Class, Constructor, Interface, Method, Property};
    let leaf = |name, kind, lines| named(QUEUE_TEXT, (name, kind), lines, Vec::new());
    let options = vec![
        leaf("tries", Property, (5, 5)),
        leaf("maxItems", Property, (6, 6)),
    ];
    let queue = vec![
        leaf("items", Property, (10, 10)),
        leaf("constructor", Constructor, (12, 12)),
        leaf("add", Method, (14, 17)),
        leaf("flush", Method, (19, 24)),
        leaf("isFull", Method, (26, 28)),
    ];
    vec![
        named(QUEUE_TEXT, ("QueueOptions", Interface), (4, 7), options),
        named(QUEUE_TEXT, ("SyncQueue", Class), (9, 29), queue),
    ]
}

fn banner_symbols() -> Vec<FileSymbol> {
    let around = [
        ("onError", SymbolKind::Property, (5, 11)),
        ("subscribeToTheQueue", SymbolKind::Function, (3, 13)),
        ("useRetryState", SymbolKind::Function, (2, 14)),
        ("SyncBanner", SymbolKind::Function, (1, 15)),
    ];
    around
        .into_iter()
        .fold(Vec::new(), |inside, (name, kind, lines)| {
            vec![named(SYNC_BANNER_TEXT, (name, kind), lines, inside)]
        })
}

fn uses_of_batch() -> Vec<TextSpan> {
    let uses = [(21, "batch of"), (22, "batch)")];
    let uses = uses.into_iter().map(|(number, text)| {
        let line = QUEUE_TEXT.lines().nth(number - 1).expect("no such line");
        let start = line.find(text).expect("no such use") as u32;
        let place = |column| TextPlace {
            line: number as u32 - 1,
            column,
        };
        TextSpan {
            start: place(start),
            end: place(start + 5),
        }
    });
    uses.collect()
}

impl Preview {
    fn open_queue(&mut self, line: u32, column: u32) {
        self.files
            .write("sync-service", QUEUE, QUEUE_TEXT.as_bytes());
        self.takod.set_symbols(queue_symbols());
        self.takod.set_same_symbol(uses_of_batch());
        self.open_with(QUEUE, line, &typescript("running"));
        self.caret_at(line, column);
        self.a_second_later();
    }

    pub(super) fn caret_at(&mut self, line: u32, column: u32) {
        self.in_window(|window, _| window.activate_window());
        self.update(|workspace, window, cx| {
            let editor = workspace.session_view().read(cx).editor().read(cx);
            let state = editor.shown_file().expect("no file is open").text.clone();
            let at = Position::new(line - 1, column - 1);
            state.update(cx, |state, cx| state.set_cursor_position(at, window, cx));
        });
    }
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn symbols_in_the_file_screens() {
    let preview = |name: &str, steps: &dyn Fn(&mut Preview)| {
        preview_editor(&format!("143-{name}"), SYMBOLS, WINDOW, steps);
    };
    preview("names-around-your-caret", &|preview| {
        preview.open_queue(21, 7)
    });
    preview("outside-every-name", &|preview| preview.open_queue(1, 1));
    preview("tree", &|preview| {
        preview.open_queue(21, 7);
        preview.press("shift-cmd-o");
    });
    preview("filter", &|preview| {
        preview.open_queue(21, 7);
        preview.press("shift-cmd-o");
        preview.write("items");
    });
    preview("no-name-matches", &|preview| {
        preview.open_queue(21, 7);
        preview.press("shift-cmd-o");
        preview.write("flsh");
    });
    preview("no-symbols", &|preview| {
        preview
            .files
            .write("sync-service", WORDS, WORDS_TEXT.as_bytes());
        preview.open_with(WORDS, 1, &typescript("running"));
        preview.press("shift-cmd-o");
    });
    preview("no-server-yet", &|preview| {
        preview
            .files
            .write("sync-service", RETRY, RETRY_TEXT.as_bytes());
        preview.open_with(RETRY, 15, &rust("starting"));
        preview.caret_at(15, 9);
        preview.press("shift-cmd-o");
    });
    preview("long-path", &|preview| {
        let text = SYNC_BANNER_TEXT.as_bytes();
        preview.files.write("sync-service", SYNC_BANNER, text);
        preview.takod.set_symbols(banner_symbols());
        preview.open_with(SYNC_BANNER, 7, &typescript("running"));
        preview.caret_at(7, 13);
    });
    preview_editor("143-tree-narrow", SYMBOLS, NARROW, |preview| {
        preview.open_queue(21, 7);
        preview.press("shift-cmd-o");
    });
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn same_symbol_and_folding_screens() {
    let preview = |name: &str, steps: &dyn Fn(&mut Preview)| {
        preview_editor(&format!("144-{name}"), FOLDS, WINDOW, steps);
    };
    preview("caret-on-a-name", &|preview| preview.open_queue(21, 16));
    preview("caret-on-no-name", &|preview| preview.open_queue(24, 4));
    preview("mouse-next-to-the-text", &|preview| {
        preview.open_queue(17, 3);
        preview.point_at(NEXT_TO_LINE_14.0, NEXT_TO_LINE_14.1);
    });
    preview("two-folded-blocks", &|preview| {
        preview.open_queue(20, 1);
        preview.press("alt-cmd-[");
        preview.caret_at(14, 22);
        preview.press("alt-cmd-[");
    });
}
