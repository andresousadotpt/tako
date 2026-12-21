use tako_search::{Ranked, rank};

const NO_LIMIT: usize = 100;

fn names<'a>(query: &str, items: &[&'a str]) -> Vec<&'a str> {
    rank(query, items, NO_LIMIT)
        .into_iter()
        .map(|found| items[found.index])
        .collect()
}

#[test]
fn letters_match_in_order() {
    assert_eq!(names("sycl", &["Notes", "sync client"]), ["sync client"]);
    assert!(names("lcys", &["sync client"]).is_empty());
}

#[test]
fn exact_beats_start_and_start_beats_the_rest() {
    let items = ["Robots", "Bots and schedules", "b_o_t_s", "Bots", "xbots"];
    let order = names("bots", &items);
    assert_eq!(order[..2], ["Bots", "Bots and schedules"]);
    assert_eq!(order.len(), items.len());
}

#[test]
fn a_whole_word_beats_scattered_letters() {
    let order = names("client", &["src/c/l/i/e/n/t.ts", "src/sync/client.ts"]);
    assert_eq!(order[0], "src/sync/client.ts");
}

#[test]
fn ties_keep_the_order_of_the_items() {
    let items = ["fix login", "fix login", "fix login"];
    let order: Vec<usize> = rank("login", &items, 2)
        .into_iter()
        .map(|found| found.index)
        .collect();
    assert_eq!(order, [0, 1]);
}

#[test]
fn every_word_must_match_in_any_order() {
    let items = ["Fix flaky login test", "Fix login", "Flaky build"];
    assert_eq!(names("flaky login", &items), ["Fix flaky login test"]);
    assert_eq!(names("login flaky", &items), ["Fix flaky login test"]);
}

#[test]
fn a_start_match_can_span_words() {
    let items = ["Now go to Notes", "Go to Notes", "Go to Notes and tours"];
    assert_eq!(
        names("go to notes", &items),
        ["Go to Notes", "Go to Notes and tours", "Now go to Notes"]
    );
}

#[test]
fn case_and_outer_spaces_dont_count() {
    assert_eq!(names("  API ", &["api"]), ["api"]);
    assert_eq!(names("api", &["API"]), ["API"]);
    assert_eq!(
        rank("API", &["api"], NO_LIMIT)[0].score,
        rank("api", &["api"], NO_LIMIT)[0].score
    );
}

#[test]
fn text_that_isnt_ascii_matches() {
    let items = ["Café menu", "日本語のメモ", "Plain"];
    assert_eq!(names("café", &items), ["Café menu"]);
    assert_eq!(names("CAFÉ", &items), ["Café menu"]);
    assert_eq!(names("本語", &items), ["日本語のメモ"]);
    assert_eq!(names("menu", &items), ["Café menu"]);
}

#[test]
fn search_signs_are_plain_letters() {
    let items = ["!important", "important", "^start", "cost$"];
    assert_eq!(names("!important", &items), ["!important"]);
    assert_eq!(names("^start", &items), ["^start"]);
    assert_eq!(names("cost$", &items), ["cost$"]);
}

#[test]
fn nothing_matches_and_nothing_to_search() {
    assert!(names("zebra", &["api", "web"]).is_empty());
    assert!(names("api", &[]).is_empty());
}

#[test]
fn an_empty_query_keeps_the_items_in_order() {
    assert_eq!(names(" ", &["web", "api"]), ["web", "api"]);
}

#[test]
fn the_limit_keeps_the_best() {
    let items = ["my api tests", "api tests", "api"];
    let best: Vec<Ranked> = rank("api", &items, 1);
    assert_eq!(best.len(), 1);
    assert_eq!(best[0].index, 2);
    assert!(rank("api", &items, 0).is_empty());
}

#[test]
fn a_very_long_query_matches_nothing_and_doesnt_stop_tako() {
    assert!(names(&"a".repeat(10_000), &["aaa"]).is_empty());
}
