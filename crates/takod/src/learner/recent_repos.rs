use std::cmp::Reverse;
use std::path::PathBuf;
use std::sync::Arc;

use jiff::Timestamp;
use jiff::tz::TimeZone;
use tako_protocol::RpcError;
use tako_protocol::learner::{
    Area, LearnerGraphParams, LearnerGraphResult, LearnerReposResult, RepoOnTheMap, WorkedOn,
};
use tako_protocol::storage::RepoId;
use time::OffsetDateTime;

use super::concepts::Concepts;
use super::count;
use super::counter::{kept_lines, last_count};
use super::graph::{RepoToDraw, Wanted};
use crate::daemon::Daemon;
use crate::progress::Months;
use crate::repo_methods::newest_folder_in;

const OPEN_AT_FIRST: usize = 2;
const MOST_OPEN: usize = 6;
const MOST_DRAWN: usize = 10;
const MOST_NAMES: usize = 3;

struct Recent {
    repo: RepoId,
    folder: Option<PathBuf>,
    worked_on: Option<OffsetDateTime>,
}

impl Recent {
    fn since(&self, start: OffsetDateTime) -> bool {
        self.worked_on.is_some_and(|at| at >= start)
    }

    fn drawn(self, daemon: &Arc<Daemon>, is_open: bool) -> RepoToDraw {
        let (lines, _) = last_count(daemon, &self.repo);
        RepoToDraw {
            lines,
            is_open,
            repo: self.repo,
            folder: self.folder,
        }
    }
}

fn newest_first(daemon: &Daemon) -> Vec<Recent> {
    let listed = daemon.list_repos();
    let newest_events = daemon.learner().newest_events();
    let moment = |used: &u64| {
        let used = i64::try_from(*used).ok()?;
        OffsetDateTime::from_unix_timestamp(used / 1000).ok()
    };
    let mut repos: Vec<Recent> = listed
        .repos
        .iter()
        .map(|own| {
            let used = own.folders.iter();
            let used = used.filter_map(|folder| moment(listed.last_used.get(folder)?));
            Recent {
                worked_on: used.max().max(newest_events.get(&own.repo).copied()),
                folder: newest_folder_in(&listed, &own.repo),
                repo: own.repo.clone(),
            }
        })
        .collect();
    repos.sort_by_key(|own| Reverse(own.worked_on));
    repos
}

pub fn months_now() -> Result<Months, RpcError> {
    Months::at(Timestamp::now(), &TimeZone::system())
        .map_err(|error| RpcError::internal(error.to_string()))
}

pub fn list(daemon: &Arc<Daemon>) -> Result<LearnerReposResult, RpcError> {
    let months = months_now()?;
    let knows_a_part_of = daemon.learner().newest_events();
    let repos = newest_first(daemon).into_iter().map(|own| {
        let this_month = own.since(months.start);
        let lines = if this_month {
            Some(last_count(daemon, &own.repo).0)
        } else {
            kept_lines(daemon, &own.repo)
        };
        let lines = lines.filter(|_| knows_a_part_of.contains_key(&own.repo));
        RepoOnTheMap {
            this_month,
            known_percent: lines.map(|lines| daemon.learner().known_share(&own.repo, &lines)),
            repo: own.repo,
        }
    });
    Ok(LearnerReposResult {
        repos: repos.collect(),
    })
}

struct Picked {
    draw: Vec<RepoToDraw>,
    worked_on: u32,
    names: Vec<RepoId>,
}

fn pick(
    daemon: &Arc<Daemon>,
    repos: Vec<Recent>,
    params: &LearnerGraphParams,
    since: Option<OffsetDateTime>,
) -> Picked {
    if let Some(wanted) = &params.repo {
        let own = repos.into_iter().filter(|own| own.repo == *wanted);
        return Picked {
            draw: own.map(|own| own.drawn(daemon, true)).collect(),
            worked_on: 0,
            names: Vec::new(),
        };
    }
    if !params.search.is_empty() {
        let kept = repos.into_iter().filter_map(|own| {
            Some(RepoToDraw {
                lines: kept_lines(daemon, &own.repo)?,
                is_open: true,
                repo: own.repo,
                folder: own.folder,
            })
        });
        return Picked {
            draw: kept.collect(),
            worked_on: 0,
            names: Vec::new(),
        };
    }
    let is_recent = |own: &Recent| since.is_none_or(|start| own.since(start));
    let (mut recent, older): (Vec<_>, Vec<_>) = repos.into_iter().partition(is_recent);
    let worked_on = count(recent.iter());
    let opened = params.open.as_deref();
    let is_open = |place: usize, repo: &RepoId| match opened {
        Some(open) => open.contains(repo),
        None => place < OPEN_AT_FIRST,
    };
    if let Some(open) = opened {
        recent.sort_by_key(|own| !open.contains(&own.repo));
    }
    let left_out = recent.split_off(recent.len().min(MOST_DRAWN));
    let names = left_out.into_iter().chain(older).map(|own| own.repo);
    let names = names.collect();
    let draw = recent.into_iter().enumerate().map(|(place, own)| {
        let is_open = place < MOST_OPEN && is_open(place, &own.repo);
        own.drawn(daemon, is_open)
    });
    Picked {
        draw: draw.collect(),
        worked_on,
        names,
    }
}

pub fn graph(
    daemon: &Arc<Daemon>,
    params: &LearnerGraphParams,
) -> Result<LearnerGraphResult, RpcError> {
    let months = months_now()?;
    let since = match params.worked_on {
        WorkedOn::ThisMonth => Some(months.start),
        WorkedOn::ThisWeek => Some(months.a_week_ago),
        WorkedOn::AnyTime => None,
    };
    let repos = newest_first(daemon);
    let every_repo = count(repos.iter());
    let params = LearnerGraphParams {
        search: params.search.trim().to_lowercase(),
        ..params.clone()
    };
    let Picked {
        draw,
        worked_on,
        mut names,
    } = pick(daemon, repos, &params, since);
    let wanted = Wanted {
        show: params.show,
        search: params.search,
        a_week_ago: months.a_week_ago,
        your_notes: your_notes(daemon)?,
        most_open: MOST_OPEN,
    };
    let drawn = daemon.learner().graph(&draw, &wanted);
    let drawn = drawn.map_err(|error| super::cant_read_concepts(daemon, &error))?;
    let more = names.split_off(names.len().min(MOST_NAMES));
    Ok(LearnerGraphResult {
        repos: every_repo,
        worked_on,
        other_repos: names,
        more_repos: count(more.iter()),
        ..drawn
    })
}

fn your_notes(daemon: &Daemon) -> Result<Vec<Area>, RpcError> {
    let concepts = Concepts::read_or_none(&daemon.config().home);
    let areas = daemon.storage().index().areas_with_your_notes(&concepts);
    areas.map_err(|error| RpcError::internal(error.to_string()))
}
