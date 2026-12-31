use std::collections::BTreeMap;

use tako_protocol::learner::{LastChange, MapArea};
use time::OffsetDateTime;

use super::events::{Happened, What};
use super::ledgers;
use super::level::{HIGHEST, KNOWN_FROM, Standing};
use super::lines::Lines;
use super::log::Log;
use crate::timestamp;

#[derive(Debug, Clone, Default)]
pub struct Area {
    pub files: u32,
    pub lines: u64,
    levels: u64,
    lowest: Option<u8>,
    highest: u8,
    written: u64,
    opened: u32,
    black_boxes: u32,
    is_high_stakes: bool,
    pub newest: Option<Newest>,
    pub last_event: Option<OffsetDateTime>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Newest {
    pub at: OffsetDateTime,
    by: Who,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Who {
    You,
    Arm(Option<String>),
}

impl Area {
    pub fn of_file(events: &[&Happened], lines: u32, is_high_stakes: bool) -> Area {
        let level = Standing::of(events).level;
        let written = events.iter().map(|own| match own.event.what {
            What::Wrote { lines } => u64::from(lines),
            _ => 0,
        });
        let is_unseen = ledgers::unseen(events).is_some();
        Area {
            files: 1,
            lines: u64::from(lines),
            levels: u64::from(level) * u64::from(lines),
            lowest: Some(level),
            highest: level,
            written: written.sum::<u64>().min(u64::from(lines)),
            opened: u32::from(level > 0),
            black_boxes: u32::from(is_unseen),
            is_high_stakes,
            newest: events.iter().rev().find_map(|own| newest_of(own)),
            last_event: events.last().map(|own| own.at),
        }
    }

    pub fn add(&mut self, other: &Area) {
        self.files += other.files;
        self.lines += other.lines;
        self.levels += other.levels;
        self.lowest = match (self.lowest, other.lowest) {
            (Some(one), Some(two)) => Some(one.min(two)),
            (one, two) => one.or(two),
        };
        self.highest = self.highest.max(other.highest);
        self.written += other.written;
        self.opened += other.opened;
        self.black_boxes += other.black_boxes;
        self.is_high_stakes |= other.is_high_stakes;
        self.last_event = self.last_event.max(other.last_event);
        let is_newer = |own: &Newest| self.newest.as_ref().is_none_or(|kept| own.at > kept.at);
        if let Some(newest) = other.newest.as_ref().filter(|own| is_newer(own)) {
            self.newest = Some(newest.clone());
        }
    }

    pub fn level(&self) -> u8 {
        let average = self.levels.checked_div(self.lines).unwrap_or(0);
        u8::try_from(average).unwrap_or(HIGHEST)
    }

    pub fn has_one_level(&self) -> bool {
        self.lowest == Some(self.highest)
    }

    pub fn shown(&self, path: &str) -> MapArea {
        MapArea {
            path: path.to_string(),
            files: self.files,
            lines: u32::try_from(self.lines).unwrap_or(u32::MAX),
            level: self.level(),
            you_wrote_most: self.written * 2 > self.lines,
            you_opened_one: self.opened > 0,
            black_boxes: self.black_boxes,
            is_high_stakes: self.is_high_stakes,
            last_change: self.newest.as_ref().map(|newest| LastChange {
                at: timestamp::of(newest.at),
                by_you: newest.by == Who::You,
                by_arm: match &newest.by {
                    Who::You => None,
                    Who::Arm(name) => name.clone(),
                },
            }),
        }
    }
}

pub fn newest_of(happened: &Happened) -> Option<Newest> {
    let by = match &happened.event.what {
        What::Wrote { .. } => Who::You,
        What::Shipped { arm, .. } => Who::Arm(arm.clone()),
        _ => return None,
    };
    Some(Newest {
        at: happened.at,
        by,
    })
}

#[derive(Default)]
pub struct Areas {
    by_path: BTreeMap<String, Area>,
}

impl Areas {
    pub fn of(log: &Log, lines: &Lines, is_high_stakes: impl Fn(&str) -> bool) -> Areas {
        let mut areas = Areas::default();
        areas.by_path.insert(String::new(), Area::default());
        for (path, own_lines) in lines.on_the_map() {
            let own = Area::of_file(&log.of_file(path), own_lines, is_high_stakes(path));
            for folder in folders_above(path) {
                match areas.by_path.get_mut(folder) {
                    Some(area) => area.add(&own),
                    None => {
                        areas.by_path.insert(folder.to_string(), own.clone());
                    }
                }
            }
            areas.by_path.insert(path.to_string(), own);
        }
        areas
    }

    pub fn has(&self, path: &str) -> bool {
        self.by_path.contains_key(path)
    }

    pub fn level_of(&self, path: &str) -> u8 {
        self.by_path.get(path).map_or(0, Area::level)
    }

    pub fn below<'a>(&'a self, folder: &'a str) -> impl Iterator<Item = (&'a str, &'a Area)> {
        let inside = self.by_path.range(folder.to_string()..);
        inside
            .map(|(path, area)| (path.as_str(), area))
            .take_while(move |(path, _)| path.starts_with(folder))
            .filter(move |(path, _)| *path != folder)
    }

    pub fn children<'a>(&'a self, folder: &'a str) -> impl Iterator<Item = (&'a str, &'a Area)> {
        let is_a_child = |path: &str| {
            let name = path[folder.len()..].trim_end_matches('/');
            !name.contains('/')
        };
        self.below(folder).filter(move |(path, _)| is_a_child(path))
    }

    pub fn one_row_per_level<'a>(&'a self, folder: &'a str, rows: &mut Vec<(&'a str, &'a Area)>) {
        for (path, area) in self.children(folder) {
            if !is_folder(path) || area.has_one_level() {
                rows.push((path, area));
            } else {
                self.one_row_per_level(path, rows);
            }
        }
    }
}

pub fn is_folder(path: &str) -> bool {
    path.ends_with('/')
}

pub fn folders_above(path: &str) -> impl Iterator<Item = &str> {
    let ends = path.match_indices('/').map(|(index, _)| &path[..=index]);
    [""].into_iter().chain(ends)
}

pub fn as_a_folder(path: &str) -> String {
    let path = path.trim_matches('/');
    if path.is_empty() {
        String::new()
    } else {
        format!("{path}/")
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Shares {
    all: u64,
    known: u64,
    unread: u64,
}

impl Shares {
    pub fn of(areas: &Areas) -> Shares {
        let files = areas.by_path.iter().filter(|(path, _)| !path.is_empty());
        let files = files.filter(|(path, _)| !is_folder(path));
        files.fold(Shares::default(), |shares, (_, file)| {
            shares.with_file(file)
        })
    }

    pub fn in_log(log: &Log, lines: &Lines) -> Shares {
        let files = lines.on_the_map();
        files.fold(Shares::default(), |shares, (path, own_lines)| {
            shares.with_file(&Area::of_file(&log.of_file(path), own_lines, false))
        })
    }

    fn with_file(self, file: &Area) -> Shares {
        let lines_if = |counts: bool| if counts { file.lines } else { 0 };
        self.with(Shares {
            all: file.lines,
            known: lines_if(file.level() >= KNOWN_FROM),
            unread: lines_if(file.black_boxes > 0),
        })
    }

    pub fn with(self, other: Shares) -> Shares {
        Shares {
            all: self.all + other.all,
            known: self.known + other.known,
            unread: self.unread + other.unread,
        }
    }

    pub fn known_percent(&self) -> u8 {
        self.percent(self.known)
    }

    pub fn unread_percent(&self) -> u8 {
        self.percent(self.unread)
    }

    fn percent(&self, part: u64) -> u8 {
        let share = (part * 100).checked_div(self.all).unwrap_or(0);
        u8::try_from(share).unwrap_or(100)
    }
}
