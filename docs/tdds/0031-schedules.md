# 0031 Schedules

**Status:** Done · 2027-01-01

## Context

A [schedule](../product/workspace.md#schedules) runs a script of yours at set times, like cron. It runs no agent and costs no tokens.

This TDD plans #67, and the half of #128 that is about schedules. [ADR 0018](../adrs/0018-bot-files.md#schedule-file) decides the file, and [ADR 0002](../adrs/0002-process-model.md#sleep-schedules-and-webhooks) says that `takod` runs its own timer. [Bots](0030-bots.md#triggers) use the same timer later for their cron trigger.

**The screens:**

- [Screen 22](../../design/previews/delegate-to-a-bot/22-schedules.png): the page, and a failed run with **Ask an agent**.
- [Screen 273](../../design/previews/delegate-to-a-bot/273-schedules-states.png): the other states, like a late run, a repo schedule that's off, and a new one.

## Goals

- Schedules run with the app closed.
- A run that was due during sleep runs once after the Mac wakes, and says so.
- A repo schedule doesn't run until you trust the repo and turn it on.
- You see the last runs of each schedule, with their output and exit code.

## Non-goals

- **Notifications.** #68 plans the notifier. Until then, a failed run shows on the page and in the sidebar.
- **Waking the Mac** for a schedule.
- **A time limit or a second try** for a run. Your script can do both.
- **Schedules that run when another one ends.**
- **A sandbox.** A schedule runs as you, like cron. That's why a repo schedule starts off.

## Design

```text
schedules/*.yaml ─> files ─> timer ─> runner ─> log and exit code ─> page
                              ↑
                    triggers.json: last due time, on or off
```

| Part   | Where                   | Its one job                                          |
| ------ | ----------------------- | ---------------------------------------------------- |
| Files  | `definitions::schedule` | Read and check each schedule file                    |
| Words  | `cron::words`           | Say when a cron line runs, in plain words            |
| Timer  | `timer`                 | Say what's due. It knows nothing about scripts       |
| Watch  | `schedules::watch`      | Ask the timer what's due, and start it               |
| Runner | `schedules::run`        | Run one script, and keep its output and exit code    |
| Log    | `schedules::log`        | The only code that writes `schedule-runs/`           |
| Page   | `schedules_page`, app   | Show the schedules, their runs, and the new one form |

### When it's due

1. `croner` finds the next time after the last due time, in your time zone.
2. The timer wakes at least every 30 seconds, and compares that time with the clock on the wall. A longer sleep doesn't work: on macOS, the clock behind Rust's timers stops while the Mac sleeps.
3. When the time has come, `takod` writes the last due time to disk, then starts the run.

- **Missed times count as one.** The run says when it was due: "The Mac was asleep at 03:00", or "tako wasn't running at 03:00".
- **A new schedule has no past.** It counts from the moment you make it, change its `cron`, or turn it on.
- **When clocks change,** `croner` runs a time that's skipped at the next valid time, and a time that comes twice only once.
- **When you travel,** the timer follows the Mac's time zone within 5 minutes. `jiff` keeps the zone that long before it reads it again.

### A run

- **Command:** `/bin/sh -c`, with the `PATH` of your login shell, like agents get ([TDD 0005](0005-agents.md#start-plan)).
- **Folder:** the root of the repo folder you turned it on in. For a global one, `folder`, or your home folder.
- **Overlap.** When the last run still works, tako skips this one and lists it as skipped.
- **Output:** both streams in one log, in order. Known secrets are removed before tako writes it. Over 1 MB, the log keeps the first 512 KB and the last 512 KB. A line over 256 KB is left out, because tako can't look for secrets in half a line.
- **Stop** ends the script and everything it started: first with SIGTERM, then with SIGKILL after 5 seconds.
- **What a script leaves running** ends with the script, so nothing works on with no one to stop it.
- **tako keeps the last 50 runs** of each schedule.
- **An update waits** until no schedule runs, as it does for arms. If `takod` crashes, the run is listed as failed: "tako stopped during this run".

### On and off

- **Yours** start on. **Turn off** in the **⋯** menu stops them.
- **A repo's** start off. The switch is on the row, and it works only once you trust the repo.
- **One you make in tako** is on from the start, also in a repo, since you wrote it yourself.
- **A trusted repo's file changes:** tako asks for your trust again. Until you answer, the schedule doesn't run. After that, its switch stays as it was ([TDD 0006](0006-gates.md#repo-trust)).

### Data

| File                                                         | What's in it                                                                    |
| ------------------------------------------------------------ | ------------------------------------------------------------------------------- |
| `schedules/<name>.yaml`, `.tako/schedules/<name>.yaml`       | The schedule. You write it, or `takod` for a new one                            |
| `triggers.json`                                              | For each global or repo schedule: the last due time, and if a global one is off |
| `repos/<repo ID>/settings.yaml`                              | `on`: the repo schedules you turned on, with the folder each one runs in        |
| `schedule-runs/<name>/` or `schedule-runs/<repo ID>/<name>/` | `runs.jsonl`: one line per run. `<run ID>.log`: its output. The ID is its time  |

A schedule can't be named `local` or `folder`, for the same reason as a bot ([TDD 0003](0003-storage.md#repo-id)).

### Messages

| Message              | What it does                                                                    |
| -------------------- | ------------------------------------------------------------------------------- |
| `schedule.list`      | Each schedule, its next time, if it's on, its last 7 runs, and its file's error |
| `schedule.runs`      | The runs of one schedule, newest first                                          |
| `schedule.log`       | The output of one run                                                           |
| `schedule.run_now`   | Start a run now. Refused while one works                                        |
| `schedule.stop`      | Stop the run                                                                    |
| `schedule.set_on`    | Turn it on or off                                                               |
| `schedule.read_cron` | A cron line in plain words and its next time, or what's wrong with it           |
| `schedule.add`       | Write a new file. Refused when the name is taken                                |
| `schedule.delete`    | Remove the file and its runs                                                    |
| `schedule.saw_run`   | You saw a failed run, so the sidebar stops counting it                          |
| `schedule.changed`   | Goes to the app when a schedule or a run changes                                |
| `schedule.output`    | A run has new output. An app that shows the run reads its log again             |

Only the app can send `schedule.run_now`, `set_on`, `add`, `delete`, and `saw_run`. An arm or a bot can't turn on a script that runs outside the sandbox.

`schedule.log` sends at most the last 400 lines or 128 KB, and says how many lines come before. `error.ask` gets one more source, `schedule`. The message is the one in [TDD 0010](0010-ask-an-agent.md#the-first-message), and the session opens in the schedule's folder.

### The page

- **The title** comes from the name: `weekly-stale-branches` shows as "Weekly stale branches". Global ones say "(global)".
- **Your schedules come first,** then one group per repo. A repo you don't trust has one line with **Review**.
- **The dots** are the last 7 runs: green passed, red failed, amber skipped, gray stopped. A run that still works has no dot yet.
- **An open row** has **Run now** and **⋯**, or **Stop** while it runs. A closed one says when it runs next, or "Off". A repo's schedule has the switch in both.
- **The runs** of an open row are the last 7. **Show all** lists the rest. The newest run shows its output when it failed or still works, and a click shows another run's.
- **A long log** starts with a link, like "899 earlier lines". It opens the log's file.
- **A run that never started** has no output, so it shows only the red box.
- **When, in words.** tako has its own words for each hour, day, and week, like "Mondays at 09:00". For any other line it uses `croner`'s.
- **The sidebar** says "1 failed" while the newest run of a schedule failed. A later run that passes clears it. So does looking at that run: it clears when you close it, pick another run, or leave the page.
- **+ Schedule** writes the file. **Every hour**, **Every day**, and **Every week** fill in the cron line, and **Cron** takes your own.

### Errors

| What fails                    | What you see                                                                       |
| ----------------------------- | ---------------------------------------------------------------------------------- |
| The file has an error         | A red box with the line, **Ask an agent**, and **Open file**. The others still run |
| The folder is gone            | The run failed: "no folder ~/repos/infra"                                          |
| The script isn't there        | The shell's own words and exit code 127                                            |
| The disk is full              | The script still runs. The run says that tako couldn't keep its output             |
| `triggers.json` can't be read | tako counts from now, keeps the broken file as `triggers.broken.json`, and logs it |

## Options

| Option                       | Verdict                                                                                                                      |
| ---------------------------- | ---------------------------------------------------------------------------------------------------------------------------- |
| **One timer in `takod`**     | **Chosen.** Bots need it too, it knows what was missed, and nothing is written outside `~/.tako`                             |
| One launchd job per schedule | No: it skips a run that was due while the Mac was off, and can't say that one was late. Each job is a file outside `~/.tako` |
| Your crontab                 | No: cron drops what's missed during sleep                                                                                    |
| **`croner` with `jiff`**     | **Chosen** in ADR 0002. `takod` has `jiff` already                                                                           |
| **The log as plain files**   | **Chosen.** You can open them, and `~/.tako` is plain files                                                                  |
| Runs in SQLite               | No: the database is a cache that tako can always rebuild. A run's output can't be rebuilt                                    |
| Queue a run that overlaps    | No: ADR 0018 decides to skip it. A slow script would never catch up                                                          |

## Checks

- **Speed:** the timer compares a few times in memory, twice a minute. The page asks for a log only when you open a run.
- **Security and privacy:** a repo schedule needs trust and your switch, both checked again right before each run. Logs go through the redaction rules. They stay on your Mac.
- **Tests:**
    - **Unit,** with a fake clock: a time missed by a sleep, several missed at once, both clock changes, a new time zone, and a schedule with no past. Each field and error of the file. tako's own words for a cron line.
    - **End to end,** with the real `takod`: a run with no app, its log with a secret removed, exit code 1, a skipped run, **Stop** with a child process, and a repo schedule before trust, after trust, and once it's on.
    - **UI:** each state of screens 22 and 273.
    - **Not covered:** a real sleep of the Mac. The fake clock stands in for it.

## Plan

1. **Files and timer.** Read and check the files, `triggers.json`, and the timer. `schedule.list` says what's next.
2. **Runs.** The runner, the log, missed and skipped runs, **Run now**, and **Stop**.
3. **The page.** The list, the runs, the log, and **Ask an agent**.
4. **Repo schedules.** The groups, the switch, and trust (#128).
5. **New, turn off, and delete.**
6. **The side-by-side check** against screens 22 and 273, in light and dark, with `make previews`.

## Open

Nothing.

What @andresousadotpt decided on 2027-01-01:

- **Screen [273](../../design/previews/delegate-to-a-bot/273-schedules-states.png)** shows what screen 22 leaves out.
- **A schedule you make in tako is on from the start,** also in a repo. One that comes with a repo starts off.

## Sources

Read on 2027-01-01.

- `croner` 5.1.3, `describe` and its `jiff` feature: https://docs.rs/croner
- `croner`, what it does when clocks change: https://github.com/Hexagon/croner-rust
- launchd and cron, a job that's due while the Mac sleeps or is off: https://developer.apple.com/library/archive/documentation/MacOSX/Conceptual/BPSystemStartup/Chapters/ScheduledJobs.html
- macOS, `mach_absolute_time` stops during sleep: https://developer.apple.com/documentation/kernel/1462446-mach_absolute_time
- Rust, which clock `Instant` uses on macOS: https://github.com/rust-lang/rust/pull/87907
- Screens that screen 273 looked at: [Cursor](https://mobbin.com/screens/8c9f4c28-46ed-4b65-acd9-e0a3762d33e4), [Hex](https://mobbin.com/screens/a9e8931d-c5f9-432d-8f2d-85bdd0554412), and [GitLab](https://mobbin.com/screens/a3c4aff6-2135-4ab6-9193-853b20634075)
