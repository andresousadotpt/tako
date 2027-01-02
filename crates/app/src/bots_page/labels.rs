use std::path::Path;

use jiff::tz::TimeZone;
use jiff::{Timestamp, ZonedDateTime};
use serde_json::{Map, Value};
use tako_protocol::CallError;
use tako_protocol::bot::{
    BotChanges, BotId, BotRun, BotRunState, BotTrigger, BotWork, ConfigChange, GitHubEvent,
    PullRequestChange, StartedBy,
};
use tako_protocol::pull_request::PullRequestEnd;
use tako_terminal::visible;

use crate::labels::{home_path, push::with_a_capital};

pub const TITLE: &str = "Bots";
pub const YOURS: &str = "Global · yours, in ~/.tako";
pub const OFF_UNTIL_YOU_TRUST: &str = "They stay off until you trust it.";
pub const CANT_LIST: &str = "tako can't list your bots";
pub const GOAL: &str = "Goal";
pub const WORKING: &str = "Working";
pub const OFF: &str = "Off";
pub const PAUSED: &str = "Paused";
pub const START_NOW: &str = "Start now";
pub const START_AGAIN: &str = "Start again";
pub const STOP: &str = "Stop";
pub const TURN_ON: &str = "Turn on";
pub const TURN_OFF: &str = "Turn off";
pub const PICK_A_FACE: &str = "Pick a face…";
pub const UPLOAD: &str = "Upload";
pub const USE_THIS_PICTURE: &str = "Use it";
pub const ANY_IMAGE_WORKS: &str =
    "Any image works: a PNG, a GIF, a photo of your cat. It's saved with the bot's file.";
pub const NO_PICTURE: &str = "This isn't a picture that tako can read. Pick another one.";
pub const CANT_READ_IT: &str = "tako can't open this file. Pick another one.";
pub const DELETE_IT: &str = "Delete…";
pub const DELETE: &str = "Delete";
pub const CHANGE_ITS_SETTINGS: &str = "Change its settings";
pub const MORE: &str = "⋯";
pub const MORE_ABOUT_IT: &str = "More";
pub const BACK: &str = "‹ Bots";
pub const SANDBOX: &str = "Sandbox";
pub const AGENT_SANDBOX_ONLY: &str = "Agent sandbox only";
pub const IN_LINE: &str = "In line: 3 bots work already";
pub const CHAT_TO_START: &str = "Chat to start";
pub const YOU_TURNED_IT_OFF: &str = "You turned it off. Nothing starts it until you turn it on.";
pub const TRIES_AGAIN: &str = "tako tries again on its own.";
pub const STARTS_ON_ITS_OWN: &str =
    "3 bots work at the same time. It starts on its own when one is done.";

pub const PLUS_NEW_BOT: &str = "+ New bot";
pub const NEW_BOT: &str = "New bot";
pub const WHAT_A_BOT_DOES: &str =
    "Give it a goal. It works until the job is done, and asks when it's stuck.";
pub const WHAT_BOTS_ARE: &str =
    "Assistants you give a goal. They work until the job is done, and ask when they're stuck.";
pub const NO_BOTS_YET: &str = "No bots yet";
pub const START_SMALL: &str = "Start with a small one. Pick an idea or write your own goal.";
pub const WRITE_A_GOAL: &str = "Write a goal…";
pub const NAME: &str = "Name";
pub const WHAT_STARTS_IT: &str = "What starts it";
pub const WHERE: &str = "Where";
pub const ONLY_FOR_ME: &str = "Only for me";
pub const SHARED_WITH_YOUR_TEAM: &str = ".tako/bots, shared with your team";
pub const IT_WORKS_IN: &str = "It works in";
pub const NO_REPO: &str = "no repo";
pub const PLUS_REPO: &str = "+ Repo";
pub const REMOVE_THE_REPO: &str = "Remove the repo";
pub const PICK_A_REPO: &str = "Pick a repo. The bot watches your PRs there.";
pub const CANCEL: &str = "Cancel";
pub const CREATE: &str = "Create";
pub const WHAT_A_NAME_IS: &str =
    "A name has small letters, digits, and single hyphens, like pr-watcher.";
pub const SECRET_SHOWS_ONCE: &str =
    "The secret shows only once. tako keeps it in your Mac's Keychain.";
pub const WAITS_FOR_THE_ADDRESS: &str = "tako makes the address…";
pub const POINT_YOUR_TUNNEL: &str = "Point your tunnel at this address on your Mac";
pub const ADD_A_WEBHOOK: &str =
    "In GitHub, add a webhook with your tunnel's address and this secret";
pub const WHERE_ON_GITHUB: &str = "Settings › Webhooks › Add webhook. Content type: application/json. Keep the path of the address.";
pub const SAVES_THE_SECRET: &str = "tako makes a secret…";
pub const CANT_SHOW_IT_AGAIN: &str =
    "tako can't show it again. A new one replaces it, so enter the new one on GitHub too.";
pub const NEW_SECRET: &str = "New secret";
pub const COPY: &str = "Copy";
pub const OPEN_GITHUB: &str = "Open GitHub";
pub const DONE: &str = "Done";
pub const WAITS_FOR_GITHUB: &str = "Waits for GitHub's test";
pub const COMES_WHEN_YOU_SAVE: &str = "It comes when you save the webhook.";

pub const CHAT: &str = "Chat";
pub const RUNS: &str = "Runs";
pub const MEMORY: &str = "Memory";
pub const SETTINGS: &str = "Settings";
pub const PARTS_OF_A_BOT: &str = "Parts of this bot";
pub const NO_RUNS_YET: &str = "No runs yet";
pub const OPEN_THE_CHAT: &str = "Open the chat";
pub const BACK_TO_NOW: &str = "Back to now";
pub const HOW_MANY_RUNS_STAY: &str =
    "tako keeps 50 runs, and each one that waits for you or has an open PR.";
pub const SHOW_THE_CHANGES: &str = "Show the changes";
pub const BACK_TO_THE_REPORT: &str = "‹ Back to the report";
pub const CHANGES_ARE_GONE: &str = "These changes are gone";
const NO_CHANGES: &str = "No changes";
pub const READS_IT_NEXT: &str = "Working: it reads it after this turn";
pub const GOES_ON_WITH_IT: &str = "Stuck: it goes on with your answer";
pub const GOES_ON_WHEN_DONE: &str = "Done: it goes on from its last run";
pub const GOES_ON_FROM_ITS_RUN: &str = "It goes on from its last run";
pub const MESSAGE_STARTS_IT: &str = "Your message starts it";
pub const TURN_IT_ON_FIRST: &str = "It's off. Turn it on first";
pub const SAVES_IT: &str = "I'll save your answer to my memory, so I won't ask again.";
pub const OR_WRITE: &str = "Or write what it should do next.";
pub const GO_ON: &str = "Go on";
pub const SAYS_GO_ON: &str = "Go on.";
pub const STOP_THE_BOT: &str = "Stop the bot";
pub const YOU_STOPPED_IT: &str = "You stopped it.";
pub const ALLOW: &str = "allow";
pub const NO_RULE: &str = "No rule can allow it";
pub const ALLOW_AND_RUN: &str = "Allow and run again";
pub const TAKE_IT_BACK: &str = "tako paused it. Take the change back if you didn't ask for it.";
const WORKED_FOR: &str = "I worked for ";
const NOT_DONE: &str = ", and I'm not done.";
const LONGEST_CHANGE: usize = 80;

pub fn title(bot: &BotId) -> String {
    let name = visible(&bot.shown_name());
    match bot.repo {
        Some(_) => name,
        None => format!("{name} (global)"),
    }
}

pub fn name(bot: &BotId) -> String {
    visible(&bot.shown_name())
}

pub fn in_a_repo(repo: &str) -> String {
    format!("Repo: {repo} · shared")
}

pub fn repo_has(repo: &str, bots: usize) -> String {
    match bots {
        1 => format!("{repo} has 1 bot"),
        bots => format!("{repo} has {bots} bots"),
    }
}

pub fn stuck(bots: usize) -> String {
    format!("{bots} stuck")
}

pub fn where_its_file_is(bot: &BotId, path: &Path, home: Option<&Path>) -> String {
    let file = path.file_name().unwrap_or_default().to_string_lossy();
    visible(&match bot.repo {
        Some(_) => format!(".tako/bots/{file}"),
        None => home_path(path, home),
    })
}

pub fn first_line(text: &str) -> String {
    let mut lines = text.lines().map(|line| {
        let line = line.trim_start_matches(['#', '-', '*', ' ', '>']);
        line.replace(['*', '`'], "").trim().to_string()
    });
    visible(&lines.find(|line| !line.is_empty()).unwrap_or_default())
}

pub fn when_and_why(run: &BotRun, now: &ZonedDateTime) -> String {
    let when = when_it_started(run, now);
    format!("{when} · {}", started_by(&run.started_by))
}

pub fn when_it_started(run: &BotRun, now: &ZonedDateTime) -> String {
    with_a_capital(&on_a_day(&run.started, now)).replacen(" at ", " ", 1)
}

pub fn you_read(run: &BotRun, now: &ZonedDateTime) -> String {
    format!("You read the run of {}", on_a_day(&run.started, now))
}

pub fn show_all_runs(runs: usize) -> String {
    format!("Show all {runs} runs")
}

pub fn how_long(run: &BotRun, now: &ZonedDateTime) -> Option<String> {
    let started: Timestamp = run.started.parse().ok()?;
    let ended = match &run.ended {
        Some(ended) => ended.parse().ok()?,
        None => now.timestamp(),
    };
    let ended = ended.to_zoned_datetime(TimeZone::UTC);
    let seconds = ended.timestamp().duration_since(started).as_secs();
    so_far(&run.started, &ended).or_else(|| Some(format!("{} s", seconds.max(0))))
}

pub fn why_it_ended(run: &BotRun) -> String {
    let question = run.question.as_ref().map(|question| &question.text);
    let why = question.or(run.why.as_ref()).map(|why| first_line(why));
    why.filter(|why| !why.is_empty())
        .unwrap_or_else(|| match run.state {
            BotRunState::Failed => "It failed.".to_string(),
            _ => "You stopped it".to_string(),
        })
}

pub fn what_it_left(run: &BotRun) -> String {
    let Some(work) = &run.work else {
        return NO_CHANGES.to_string();
    };
    if let Some(url) = &work.pull_request {
        let number = url.rsplit('/').next().unwrap_or_default();
        let ended = match work.pull_request_ended {
            Some(PullRequestEnd::Merged) => ", merged",
            Some(PullRequestEnd::Closed) => ", closed",
            None => "",
        };
        return visible(&format!("PR #{number}{ended}"));
    }
    what_it_committed(work).unwrap_or_else(|| NO_CHANGES.to_string())
}

fn what_it_committed(work: &BotWork) -> Option<String> {
    let BotChanges { commits, files } = work.changes.as_ref()?;
    let commits = plural(*commits, "commit");
    let branch = work.branch.as_deref().unwrap_or("its branch");
    let files = plural(*files, "file");
    Some(visible(&format!("{commits} on {branch} · {files}")))
}

fn plural(count: usize, what: &str) -> String {
    let more = if count == 1 { "" } else { "s" };
    format!("{count} {what}{more}")
}

pub fn the_first_run(trigger: &BotTrigger, now: &ZonedDateTime) -> String {
    let first = match trigger {
        BotTrigger::You => return "It starts when you write to it.".to_string(),
        BotTrigger::Cron {
            next: Some(next), ..
        } => format!("The first one is {}.", on_a_day(next, now)),
        BotTrigger::Cron { next: None, .. } => return "It has no next time.".to_string(),
        BotTrigger::YourPullRequests { .. } => {
            "The first one comes when one of your PRs changes.".to_string()
        }
        BotTrigger::Command { .. } => {
            "The first one comes when its command says something new.".to_string()
        }
        BotTrigger::Webhook { .. } => "The first one comes when GitHub sends an event.".to_string(),
    };
    format!("{first} Or start it now.")
}

pub fn name_is_taken(name: &str, repo: Option<&str>) -> String {
    match repo {
        Some(repo) => format!("{repo} has a bot named {name} already."),
        None => format!("You have a bot named {name} in ~/.tako/bots already."),
    }
}

pub fn connect(bot: &BotId) -> String {
    format!("Connect {} to GitHub", visible(&bot.name))
}

pub fn pick_the_events(events: &str) -> String {
    format!("Pick the same events: {events}")
}

pub fn github_reached(at: &str, now: &ZonedDateTime) -> String {
    format!("GitHub reached tako {}", on_a_day(at, now))
}

pub fn cant_make_a_secret(why: &str) -> String {
    format!("tako can't make a secret: {why}")
}

pub fn is_stuck(bot: &BotId) -> String {
    format!("{} is stuck", name(bot))
}

pub fn failed(bot: &BotId) -> String {
    format!("{} couldn't finish", name(bot))
}

pub fn failed_at(bot: &BotId, run: &BotRun, now: &ZonedDateTime) -> String {
    let when = on_a_day(&run.started, now);
    let when = when.strip_prefix("today ").unwrap_or(&when);
    format!("{} failed {when}: {}", name(bot), why_it_ended(run))
}

pub fn stopped_by_itself(bot: &BotId, why: &str) -> (String, String) {
    let name = name(bot);
    let limit = why.strip_prefix(WORKED_FOR);
    match limit.and_then(|rest| rest.strip_suffix(NOT_DONE)) {
        Some(limit) => (
            format!("{name} stopped after {limit}"),
            "It isn't done yet.".to_string(),
        ),
        None => (format!("{name} stopped by itself"), why.to_string()),
    }
}

pub fn done_in(run: &BotRun) -> String {
    let ended = run.ended.as_ref().and_then(|at| at.parse().ok());
    let ended = ended.map(|ended: Timestamp| ended.to_zoned_datetime(TimeZone::UTC));
    match ended.and_then(|ended| so_far(&run.started, &ended)) {
        Some(time) => format!("Done · {time}"),
        None => "Done".to_string(),
    }
}

pub fn when_and_how_many_files(run: &BotRun, files: u32, now: &ZonedDateTime) -> String {
    let when = when_it_started(run, now);
    match files {
        0 => when,
        1 => format!("{when} · 1 file"),
        files => format!("{when} · {files} files"),
    }
}

pub fn what_was_deleted(run: &BotRun) -> String {
    let branch = run.work.as_ref().and_then(|work| work.branch.as_deref());
    match branch {
        Some(branch) => visible(&format!("The worktree of {branch} was deleted.")),
        None => "Its worktree was deleted.".to_string(),
    }
}

pub fn open_pull_request(url: &str) -> String {
    let number = url.rsplit('/').next().unwrap_or_default();
    match number.parse::<u64>() {
        Ok(number) => format!("Open PR #{number}"),
        Err(_) => "Open the PR".to_string(),
    }
}

pub fn blocked(things: usize) -> String {
    match things {
        1 => "tako blocked 1 thing".to_string(),
        things => format!("tako blocked {things} things"),
    }
}

pub fn adds_rules(rules: usize) -> String {
    let rules = match rules {
        1 => "1 rule".to_string(),
        rules => format!("{rules} rules"),
    };
    format!("Adds {rules} to its file. Then it starts over.")
}

pub fn changed_settings(bot: &BotId, agent: Option<&str>) -> String {
    let whose = agent.map_or("your agent's".to_string(), |agent| format!("your {agent}"));
    format!("{} changed {whose} settings", name(bot))
}

pub fn what_changed_in(change: &ConfigChange) -> String {
    let field = change.field.trim_start_matches('/').replace('/', ".");
    let what = match (keys_of(&change.before), keys_of(&change.after)) {
        (before, Some(after)) => changed_keys(&before.unwrap_or_default(), &after),
        _ => change
            .after
            .clone()
            .unwrap_or_else(|| "removed".to_string()),
    };
    let what = what.split_whitespace().collect::<Vec<_>>().join(" ");
    let shown: String = what.chars().take(LONGEST_CHANGE).collect();
    let cut = if shown == what { "" } else { "…" };
    format!("{field}: {shown}{cut}")
}

fn keys_of(value: &Option<String>) -> Option<Map<String, Value>> {
    serde_json::from_str(value.as_deref()?).ok()
}

fn changed_keys(before: &Map<String, Value>, after: &Map<String, Value>) -> String {
    let now = after
        .iter()
        .filter_map(|(key, value)| match before.get(key) {
            None => Some(format!("+ {key} {value}")),
            Some(old) if old != value => Some(format!("{key} {value}")),
            Some(_) => None,
        });
    let gone = before.keys().filter(|key| !after.contains_key(*key));
    let gone = gone.map(|key| format!("− {key}"));
    now.chain(gone).collect::<Vec<_>>().join(", ")
}

fn in_your_zone(at: &str, zone: &TimeZone) -> Option<ZonedDateTime> {
    let at: Timestamp = at.parse().ok()?;
    Some(at.to_zoned_datetime(zone.clone()))
}

pub fn so_far(started: &str, now: &ZonedDateTime) -> Option<String> {
    let started = in_your_zone(started, now.time_zone())?;
    let minutes = now
        .timestamp()
        .duration_since(started.timestamp())
        .as_mins();
    match (minutes / 60, minutes % 60) {
        (_, _) if minutes < 1 => None,
        (0, minutes) => Some(format!("{minutes} min")),
        (hours, 0) => Some(format!("{hours} h")),
        (hours, minutes) => Some(format!("{hours} h {minutes} min")),
    }
}

pub fn working_for(run: &BotRun, now: &ZonedDateTime) -> String {
    match so_far(&run.started, now) {
        Some(time) => format!("{WORKING} · {time}"),
        None => WORKING.to_string(),
    }
}

pub fn when_in_the_list(at: &str, now: &ZonedDateTime) -> String {
    let Some(at) = in_your_zone(at, now.time_zone()) else {
        return String::new();
    };
    let ago = now.timestamp().duration_since(at.timestamp());
    let days = (now.date() - at.date()).get_days();
    let form = match days {
        _ if ago.as_secs() < 60 => return "now".to_string(),
        0 => "%H:%M",
        1..=6 => "%a",
        _ => "%-d %b",
    };
    at.strftime(form).to_string()
}

pub fn on_a_day(at: &str, now: &ZonedDateTime) -> String {
    let Some(at) = in_your_zone(at, now.time_zone()) else {
        return visible(at);
    };
    let day = match (now.date() - at.date()).get_days() {
        0 => "today".to_string(),
        1 => "yesterday".to_string(),
        -1 => "tomorrow".to_string(),
        _ => at.strftime("%a %-d %b").to_string(),
    };
    format!("{day} at {}", at.strftime("%H:%M"))
}

pub fn every(every_ms: u64) -> String {
    let seconds = every_ms / 1000;
    match (seconds / 3600, seconds / 60) {
        (1, 60) => "every hour".to_string(),
        (hours, minutes) if hours > 0 && minutes.is_multiple_of(60) => {
            format!("every {hours} hours")
        }
        (_, 1) if seconds == 60 => "every minute".to_string(),
        (_, minutes) if minutes > 0 && seconds.is_multiple_of(60) => {
            format!("every {minutes} minutes")
        }
        _ => format!("every {seconds} seconds"),
    }
}

pub fn what_starts_it(trigger: &BotTrigger, repo: Option<&str>) -> String {
    match (trigger, repo) {
        (BotTrigger::You, _) => "You start it".to_string(),
        (BotTrigger::Cron { when, .. }, _) => with_a_capital(when),
        (BotTrigger::YourPullRequests { .. }, Some(repo)) => format!("Your PRs in {repo}"),
        (BotTrigger::YourPullRequests { .. }, None) => "Your PRs".to_string(),
        (BotTrigger::Command { .. }, _) => "When a command says something new".to_string(),
        (BotTrigger::Webhook { .. }, _) => "From GitHub".to_string(),
    }
}

pub fn how_it_starts(trigger: &BotTrigger, newest: Option<&BotRun>, now: &ZonedDateTime) -> String {
    let last = newest.filter(|run| {
        matches!(
            (&run.started_by, trigger),
            (
                StartedBy::PullRequests { .. },
                BotTrigger::YourPullRequests { .. }
            ) | (StartedBy::Command { .. }, BotTrigger::Command { .. })
                | (StartedBy::Webhook { .. }, BotTrigger::Webhook { .. })
        )
    });
    let last = last.map(|run| format!(" Last change: {}.", on_a_day(&run.started, now)));
    let last = last.unwrap_or_default();
    match trigger {
        BotTrigger::You => "It starts when you write to it.".to_string(),
        BotTrigger::Cron { next, .. } => match next {
            Some(next) => format!("Next: {}.", on_a_day(next, now)),
            None => "It has no next time.".to_string(),
        },
        BotTrigger::YourPullRequests { every_ms } => {
            format!("Looks at your PRs {}.{last}", every(*every_ms))
        }
        BotTrigger::Command { run, every_ms } => {
            format!("Runs {} {}.{last}", first_line(run), every(*every_ms))
        }
        BotTrigger::Webhook { events } => {
            format!("GitHub sends: {}.{last}", visible(&events.join(", ")))
        }
    }
}

pub fn started_by(started_by: &StartedBy) -> String {
    match started_by {
        StartedBy::You => "You started it".to_string(),
        StartedBy::Message { .. } => "Your message started it".to_string(),
        StartedBy::Timer { late: None, .. } => "Started at its set time".to_string(),
        StartedBy::Timer { late: Some(_), .. } => {
            "Started late: the Mac was asleep, or tako was closed".to_string()
        }
        StartedBy::PullRequests { changes } => {
            let changes: Vec<String> = changes.iter().map(what_changed).collect();
            format!("GitHub: {}", and_more(&changes, 0))
        }
        StartedBy::Command { .. } => "Its command said something new".to_string(),
        StartedBy::Webhook { events, left_out } => {
            let events: Vec<String> = events.iter().map(what_github_sent).collect();
            format!("GitHub: {}", and_more(&events, *left_out))
        }
    }
}

fn what_changed(change: &PullRequestChange) -> String {
    let number = change.number;
    let what = change.what.first().map_or("changed", String::as_str);
    let what = what.split(". ").next().unwrap_or(what);
    let what = what.split(", http").next().unwrap_or(what);
    let what = visible(what.trim_end_matches('.'));
    match what.strip_prefix("It ") {
        Some(rest) => format!("#{number} {rest}"),
        None if change.what.is_empty() => format!("#{number} {what}"),
        None => format!("#{number}: {}", with_a_small_letter(&what)),
    }
}

pub fn why_it_works(started_by: &StartedBy) -> String {
    let started = self::started_by(started_by);
    match started.starts_with("GitHub") {
        true => format!("Started by {started}."),
        false => format!("{started}."),
    }
}

pub fn with_a_small_letter(text: &str) -> String {
    let first_word = text.split_whitespace().next().unwrap_or_default();
    let is_you = first_word == "I" || first_word.starts_with("I'");
    if is_you || first_word.chars().skip(1).any(char::is_uppercase) {
        return text.to_string();
    }
    let mut letters = text.chars();
    match letters.next() {
        Some(first) => first.to_lowercase().chain(letters).collect(),
        None => String::new(),
    }
}

fn what_github_sent(event: &GitHubEvent) -> String {
    let what = event.name.replace('_', " ");
    let did = event.action.iter().map(|action| action.replace('_', " "));
    let title = event.title.iter().map(|title| format!("“{title}”"));
    let words: Vec<String> = [what].into_iter().chain(did).chain(title).collect();
    visible(&words.join(" "))
}

fn and_more(what: &[String], left_out: usize) -> String {
    let first = what.first().cloned().unwrap_or_default();
    match what.len().saturating_sub(1) + left_out {
        0 => first,
        more => format!("{first}, and {more} more"),
    }
}

pub fn came_with(repo: &str) -> String {
    format!("It came with {repo}, so it starts off. Read its goal and its settings first.")
}

pub fn only_its_own_sandbox(agent: &str) -> String {
    format!("tako's sandbox doesn't work here, so only {agent}'s own sandbox holds it.")
}

pub fn cant_check(why: &str) -> String {
    format!("Can't check: {}", with_a_small_letter(&first_line(why)))
}

pub fn needs_the_server(server: &str) -> String {
    format!("Needs the {} server", visible(server))
}

pub fn it_needs_the_server(bot: &BotId, server: &str) -> String {
    format!("{} needs the server {}", name(bot), visible(server))
}

pub const NOT_IN_YOUR_SERVERS: &str = "It isn't in your MCP servers, so the bot can't start.";

pub fn add_the_server(server: &str) -> String {
    format!("Add {}", visible(server))
}

pub fn cant_read(file: &str) -> String {
    format!("tako can't read {file}")
}

pub fn pick_a_face_for(bot: &BotId) -> String {
    format!("Pick a face for {}", name(bot))
}

pub fn delete_question(bot: &BotId) -> String {
    format!("Delete {}?", name(bot))
}

pub fn what_delete_removes(repo: Option<&str>) -> String {
    let place = repo.unwrap_or("~/.tako/bots");
    let removes = format!(
        "This removes its file from {place}, its runs, and its memory. Its branches and PRs stay."
    );
    match repo {
        Some(_) => format!("{removes} Your team still has the file until you push."),
        None => removes,
    }
}

pub fn cant_do(what: &str, error: &CallError) -> String {
    format!("tako can't {what}: {error}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn now() -> ZonedDateTime {
        "2026-12-18T12:02:00+00:00[UTC]".parse().unwrap()
    }

    fn bot() -> BotId {
        BotId {
            repo: None,
            name: "pr-watcher".to_string(),
        }
    }

    #[test]
    fn a_limit_is_in_the_title_and_another_reason_below_it() {
        let (title, text) = stopped_by_itself(&bot(), "I worked for 30 turns, and I'm not done.");
        assert_eq!(title, "PR watcher stopped after 30 turns");
        assert_eq!(text, "It isn't done yet.");
        let (title, text) = stopped_by_itself(&bot(), "I stopped making progress.");
        assert_eq!(title, "PR watcher stopped by itself");
        assert_eq!(text, "I stopped making progress.");
    }

    #[test]
    fn a_changed_setting_shows_only_what_is_new_or_gone() {
        let change = |before: Option<&str>, after: Option<&str>| ConfigChange {
            file: "/Users/example/.claude.json".into(),
            field: "/mcpServers".to_string(),
            before: before.map(str::to_string),
            after: after.map(str::to_string),
        };
        let old = r#"{"sentry": {"url": "https://example.com"}, "old": 1}"#;
        let new = r#"{"sentry": {"url": "https://example.com"}, "tracker": "npx"}"#;
        assert_eq!(
            what_changed_in(&change(Some(old), Some(new))),
            "mcpServers: + tracker \"npx\", − old"
        );
        assert_eq!(
            what_changed_in(&change(None, Some("plain text"))),
            "mcpServers: plain text"
        );
        assert_eq!(
            what_changed_in(&change(Some("a"), None)),
            "mcpServers: removed"
        );
    }

    #[test]
    fn a_time_gets_shorter_the_newer_it_is() {
        for (at, shown) in [
            ("2026-12-18T12:01:30Z", "now"),
            ("2026-12-18T08:00:00Z", "08:00"),
            ("2026-12-17T23:00:00Z", "Thu"),
            ("2026-12-14T09:00:00Z", "Mon"),
            ("2026-12-03T09:00:00Z", "3 Dec"),
        ] {
            assert_eq!(when_in_the_list(at, &now()), shown);
        }
    }

    #[test]
    fn a_pull_request_that_changed_reads_as_one_line() {
        let change = |what: &str| PullRequestChange {
            url: "https://github.com/acme/api/pull/431".to_string(),
            title: "Fix uploads".to_string(),
            number: 431,
            head: None,
            what: vec![what.to_string()],
        };
        let changes = vec![
            change("It has new commits. The newest is 9f2c4e1."),
            change("A check failed: build, https://example.com/1"),
        ];
        assert_eq!(what_changed(&changes[1]), "#431: a check failed: build");
        assert_eq!(
            started_by(&StartedBy::PullRequests { changes }),
            "GitHub: #431 has new commits, and 1 more"
        );
    }

    #[test]
    fn only_a_plain_first_word_gets_a_small_letter() {
        for (text, small) in [
            ("Where is the log?", "where is the log?"),
            ("A check failed.", "a check failed."),
            ("I can't find it.", "I can't find it."),
            ("I'm lost.", "I'm lost."),
            ("GitHub is down.", "GitHub is down."),
            ("", ""),
        ] {
            assert_eq!(with_a_small_letter(text), small);
        }
    }

    #[test]
    fn a_heartbeat_says_how_often_it_looks() {
        for (seconds, said) in [
            (30, "every 30 seconds"),
            (60, "every minute"),
            (300, "every 5 minutes"),
            (3600, "every hour"),
            (7200, "every 2 hours"),
        ] {
            assert_eq!(every(seconds * 1000), said);
        }
    }

    #[test]
    fn a_report_shows_its_first_line_with_no_marks() {
        let report = "\n## **Fixed** the `upload` test\n\nIt raced.";
        assert_eq!(first_line(report), "Fixed the upload test");
    }
}
