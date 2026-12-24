use super::right_pane::*;
use super::*;
use crate::side_pane::Tab;

pub(super) const TEST: &str = "src/sync/client.test.ts";
pub(super) const CLIENT: &str = "src/sync/client.ts";
const INDEX: &str = "src/sync/index.ts";
pub(super) const MOCK: &str = "src/sync/mock.ts";
const BANNER_TEST: &str = "src/components/SyncBanner.test.tsx";
pub(super) const BANNER: &str = "src/components/SyncBanner.tsx";
const TEXTS: &str = "src/i18n/en.json";

const NARROWEST_WITH_A_PANE: f32 = 1_181.;

const STATES: &str = "138-diff-story-states";
const PROMPT: &str = "Add retry with backoff to the sync client.\nDon't send a write twice.";
const LONG_PROMPT: &str = "Add retry with backoff to the sync client. Writes fail on flaky Wi-Fi, and people press Save again, so the server gets the same write twice. Try 3 times and wait longer each time. Send a key with each batch, so the server saves it once. Show “Retrying…” in the web app while it waits, and keep the…";

const SHORT_WHYS: (&str, &str) = (
    "Writes failed on flaky Wi-Fi, and a retry by hand sent some of them twice.",
    PROMPT,
);
const LONG_WHYS: (&str, &str) = (
    "Writes failed on flaky Wi-Fi, and a retry by hand sent some of them twice. The client now sends the same key with each try, so the server saves a batch only once.",
    LONG_PROMPT,
);

const TEST_CHANGE: &str = r"@@ -1,20 +1,62 @@
{above} test('sends a batch once', async () => {
   await push(batch)
 })
+
+test('sends a failed batch again', async () => {
+  server.failOnce()
+  await push(batch)
+  expect(server.saved).toEqual([batch])
+})
{more}";
const CLIENT_CHANGE: &str = r"@@ -1,30 +1,31 @@
{above} export async function push(batch: Batch) {
-  return api.post('/sync', batch)
+  const key = batch.id
+  return withRetry(() => api.post('/sync', batch, { key }))
 }
";
const INDEX_CHANGE: &str = r"@@ -1,5 +1,5 @@
{above} export { push } from './client'
-export { get } from '../lib/net'
+export { get, withRetry } from '../lib/net'
";
const MOCK_CHANGE: &str = r"@@ -1,11 +1,16 @@
{above} export function mockServer() {
-  return { saved: [] }
+  let failures = 0
+  return {
+    saved: [],
+    failOnce: () => failures++,
+    failures: () => failures,
+  }
 }
";

fn with_lines(patch: &str, above: usize, more: usize) -> String {
    patch
        .replace("{above}", &" \n".repeat(above))
        .replace("{more}", &"+\n".repeat(more))
}

pub(super) fn sync_files() -> Value {
    json!([
        sample_changed_file(TEST, 42, 0),
        sample_changed_file(CLIENT, 2, 1),
        sample_changed_file(INDEX, 1, 1),
        sample_changed_file(MOCK, 6, 1),
    ])
}

pub(super) fn web_files() -> Value {
    json!([
        sample_changed_file(BANNER_TEST, 18, 0),
        sample_changed_file(BANNER, 4, 1),
        sample_changed_file(TEXTS, 1, 0),
    ])
}

pub(super) fn at_rest(worktrees: &[Value]) -> Arc<FakeTakod> {
    let takod = with_worktrees(worktrees);
    let repo = |name: &str| {
        json!({
            "repo": format!("github.com/acme/{name}"),
            "folder": sample_folder(name),
        })
    };
    takod.set_reply(
        method::SESSION_GET,
        json!({
            "session": SAMPLE_SESSION,
            "folders": [sample_folder(SYNC), sample_folder(WEB)],
            "repos": [repo(SYNC), repo(WEB)],
            "mode": "ask",
            "model": null,
            "arms": [
                sample_arm("reader", "claude-code", false),
                sample_arm("writer", "codex", false),
                sample_arm("tester", "claude-code", false),
            ],
        }),
    );
    set_counted_diffs(&takod, WEB, &web_files());
    let sync = sample_worktree_folder(SYNC);
    let texts = [
        (TEST, with_lines(TEST_CHANGE, 17, 36)),
        (CLIENT, with_lines(CLIENT_CHANGE, 27, 0)),
        (INDEX, with_lines(INDEX_CHANGE, 3, 0)),
        (MOCK, with_lines(MOCK_CHANGE, 8, 0)),
    ];
    for (path, text) in texts {
        takod.set_diff(&sync, path, patch(&text));
    }
    takod.set_diff(&sample_worktree_folder(WEB), BANNER, banner_diff());
    takod
}

fn both_repos() -> Arc<FakeTakod> {
    at_rest(&[
        sample_worktree(SYNC, "tester", &sync_files()),
        sample_worktree(WEB, "writer", &web_files()),
    ])
}

pub(super) fn entry(repo: &str, what: Option<&str>, paths: &[&str]) -> Value {
    json!({
        "repo": format!("github.com/acme/{repo}"),
        "worktree": sample_worktree_folder(repo),
        "what": what,
        "paths": paths,
    })
}

fn main_change() -> Vec<Value> {
    vec![entry(SYNC, None, &[CLIENT]), entry(WEB, None, &[BANNER])]
}

fn texts_with_a_test() -> Value {
    let what = "New text for “Retrying…”, with a test";
    entry(WEB, Some(what), &[TEXTS, BANNER_TEST])
}

fn side_effects() -> Vec<Value> {
    vec![
        entry(SYNC, Some("4 new tests, 1 changed mock"), &[TEST, MOCK]),
        entry(SYNC, Some("index.ts exports withRetry()"), &[INDEX]),
        texts_with_a_test(),
    ]
}

fn from_the_prompt(text: &str) -> Vec<Value> {
    vec![json!({"text": text, "repo": null, "from": "prompt"})]
}

pub(super) fn tell(
    takod: Arc<FakeTakod>,
    why: Vec<Value>,
    main: Vec<Value>,
    side_effects: Vec<Value>,
) -> Arc<FakeTakod> {
    let story = json!({
        "why": why,
        "main": main,
        "side_effects": side_effects,
        "revision": 1,
    });
    takod.set_reply(method::STORY_GET, story);
    takod
}

fn whole_story() -> Arc<FakeTakod> {
    let why = from_the_prompt(PROMPT);
    tell(both_repos(), why, main_change(), side_effects())
}

fn only_paths() -> Arc<FakeTakod> {
    let paths = [
        entry(SYNC, None, &[INDEX, TEST, MOCK]),
        entry(WEB, None, &[BANNER_TEST, TEXTS]),
    ];
    let why = from_the_prompt(PROMPT);
    tell(both_repos(), why, main_change(), paths.to_vec())
}

fn long_why() -> Arc<FakeTakod> {
    let why = from_the_prompt(LONG_PROMPT);
    tell(both_repos(), why, main_change(), side_effects())
}

fn why_per_repo() -> Arc<FakeTakod> {
    let why = |repo: &str, text: &str| {
        json!({
            "text": text,
            "repo": format!("github.com/acme/{repo}"),
            "from": "writer",
        })
    };
    let whys = vec![
        why(
            SYNC,
            "Writes failed on flaky Wi-Fi, and a retry by hand sent some of them twice.",
        ),
        why(
            WEB,
            "People pressed Save again, because the page didn't say that it was still trying.",
        ),
    ];
    tell(both_repos(), whys, main_change(), side_effects())
}

fn why_from_two_places(
    (from_the_writer, prompt): (&str, &str),
    with_the_prompt: &[&str],
) -> Arc<FakeTakod> {
    let why = |repo: &str, text: &str, from: &str| {
        json!({
            "text": text,
            "repo": format!("github.com/acme/{repo}"),
            "from": from,
        })
    };
    let mut whys = vec![why(SYNC, from_the_writer, "writer")];
    whys.extend(
        with_the_prompt
            .iter()
            .map(|repo| why(repo, prompt, "prompt")),
    );
    tell(both_repos(), whys, main_change(), side_effects())
}

fn smallest_pane() -> Look {
    Look {
        window: (NARROWEST_WITH_A_PANE, SCREEN_HEIGHT),
        ..DIFF
    }
}

fn no_why() -> Arc<FakeTakod> {
    tell(both_repos(), Vec::new(), main_change(), side_effects())
}

fn no_side_effects() -> Arc<FakeTakod> {
    let takod = at_rest(&[
        sample_worktree(SYNC, "tester", &json!([sample_changed_file(CLIENT, 2, 1)])),
        sample_worktree(WEB, "writer", &json!([sample_changed_file(BANNER, 4, 1)])),
    ]);
    tell(takod, from_the_prompt(PROMPT), main_change(), Vec::new())
}

fn no_story() -> Arc<FakeTakod> {
    let takod = both_repos();
    takod.time_out_on(method::STORY_GET);
    takod
}

fn with_hidden_characters() -> Arc<FakeTakod> {
    const HIDDEN_CLIENT: &str = "src/sync/cli\u{200b}ent.ts";
    const HIDDEN_TEST: &str = "src/sync/\u{202e}client.test.ts";
    let files = json!([
        sample_changed_file(HIDDEN_CLIENT, 2, 1),
        sample_changed_file(HIDDEN_TEST, 42, 0),
    ]);
    let takod = at_rest(&[sample_worktree(SYNC, "tester", &files)]);
    let main = vec![entry(SYNC, None, &[HIDDEN_CLIENT])];
    let what = Some("4 new\u{3164} tests 👨\u{200d}👩\u{200d}👧");
    let side_effects = vec![entry(SYNC, what, &[HIDDEN_TEST])];
    let why = from_the_prompt("Add retry\u{200b} with backoff to the sync client.");
    tell(takod, why, main, side_effects)
}

fn gone_worktree() -> Arc<FakeTakod> {
    let mut gone = sample_worktree(SYNC, "writer", &json!([]));
    gone["watching"] = json!("gone");
    let takod = at_rest(&[gone, sample_worktree(WEB, "tester", &web_files())]);
    let main = vec![entry(WEB, None, &[BANNER])];
    let why = from_the_prompt(PROMPT);
    tell(takod, why, main, vec![texts_with_a_test()])
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn diff_story_screens() {
    let narrow = Look {
        window: NARROW,
        ..DIFF
    };
    preview_pane("137-diff-story", "137-diff-story", whole_story, DIFF);
    preview_pane(
        "139-diff-story-narrow",
        "139-diff-story-narrow",
        whole_story,
        narrow,
    );
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn hidden_characters_in_a_story_screens() {
    let files = Look {
        tab: Some(Tab::Files),
        ..DIFF
    };
    let story = "137-hidden-characters";
    preview_pane(story, "137-diff-story", with_hidden_characters, DIFF);
    let list = "101-hidden-characters";
    preview_pane(list, "101-files-tab", with_hidden_characters, files);
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn diff_story_states() {
    let open_tests = Look {
        opens: Some((SYNC, TEST)),
        ..DIFF
    };
    let open_index = Look {
        opens: Some((SYNC, INDEX)),
        ..DIFF
    };
    preview_pane("138-open-side-effect", STATES, whole_story, open_tests);
    preview_pane("138-only-paths", STATES, only_paths, open_index);
    preview_pane("138-long-why", STATES, long_why, DIFF);
    preview_pane("138-why-per-repo", STATES, why_per_repo, DIFF);
    preview_pane("138-no-why", STATES, no_why, DIFF);
    preview_pane("138-no-side-effects", STATES, no_side_effects, DIFF);
    preview_pane("138-no-story", STATES, no_story, DIFF);
    preview_pane("138-worktree-gone", STATES, gone_worktree, DIFF);
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn why_from_two_places_screens() {
    let mockup = "168-why-from-two-places";
    let narrow = Look {
        window: NARROW,
        ..DIFF
    };
    let short = || why_from_two_places(SHORT_WHYS, &[WEB]);
    let long = || why_from_two_places(LONG_WHYS, &[WEB]);
    for (size, look) in [
        ("", DIFF),
        ("-narrow", narrow),
        ("-smallest", smallest_pane()),
    ] {
        preview_pane(&format!("168-short{size}"), mockup, short, look);
        preview_pane(&format!("168-long{size}"), mockup, long, look);
    }
}

#[test]
#[ignore = "renders with Metal and macOS's fonts: run with make previews"]
fn one_prompt_for_several_repos_screens() {
    let mockup = "178-one-prompt-two-repos";
    let two_repos = || why_from_two_places(SHORT_WHYS, &["api", WEB]);
    let long = || why_from_two_places(LONG_WHYS, &["api", WEB]);
    let four_repos = || why_from_two_places(SHORT_WHYS, &["api", WEB, "infra", "docs"]);
    for (size, look) in [("", DIFF), ("-smallest", smallest_pane())] {
        preview_pane(&format!("178-two-repos{size}"), mockup, two_repos, look);
        preview_pane(&format!("178-long{size}"), mockup, long, look);
        preview_pane(&format!("178-four-repos{size}"), mockup, four_repos, look);
    }
}
