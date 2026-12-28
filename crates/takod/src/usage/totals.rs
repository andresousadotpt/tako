use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::Path;

use rusqlite::{Connection, OptionalExtension, Row, params};
use rusqlite_migration::{M, Migrations};
use tako_protocol::arm::ArmId;
use tako_protocol::types::SessionId;
use tako_protocol::usage::{ArmUsage, ContextUse, TokensUsed, UsageLogSumResult};

use super::log::{self, Line, UsageLog};
use crate::index::{OpenError, create_private_folder, open_writer};
use crate::timestamp;

pub const DATABASE_FILE: &str = "usage.db";

pub type ArmKey = (SessionId, ArmId);

const MOST_IN_A_LINE: u64 = 1 << 40;

const ARMS: &str = "SELECT session, arm, SUM(tokens), used, size, MAX(id) \
    FROM turns GROUP BY session, arm";
const AGENTS: &str = "SELECT agent, SUM(tokens) FROM turns \
    WHERE at >= ?1 GROUP BY agent ORDER BY SUM(tokens) DESC, agent";
const BOTS: &str = "SELECT bot, SUM(tokens) FROM turns \
    WHERE at >= ?1 AND bot IS NOT NULL GROUP BY bot ORDER BY SUM(tokens) DESC, bot";

#[derive(Debug)]
pub enum TotalsError {
    Sqlite(rusqlite::Error),
    Log(io::Error),
}

impl std::fmt::Display for TotalsError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TotalsError::Sqlite(error) => write!(formatter, "SQLite: {error}"),
            TotalsError::Log(error) => write!(formatter, "usage log: {error}"),
        }
    }
}

impl From<rusqlite::Error> for TotalsError {
    fn from(error: rusqlite::Error) -> TotalsError {
        TotalsError::Sqlite(error)
    }
}

impl From<io::Error> for TotalsError {
    fn from(error: io::Error) -> TotalsError {
        TotalsError::Log(error)
    }
}

pub struct Totals {
    database: Connection,
}

impl Totals {
    pub fn open(cache: &Path) -> Result<Totals, OpenError> {
        let path = cache.join(DATABASE_FILE);
        if let Err(error) = create_private_folder(cache) {
            tracing::warn!(%error, "can't create the cache folder");
        }
        let database = open_writer(&path, &migrations())
            .or_else(|error| {
                tracing::warn!(%error, "can't open the usage totals, so they're built again");
                remove(cache);
                open_writer(&path, &migrations())
            })
            .or_else(|error| {
                tracing::warn!(%error, "can't keep the usage totals in the cache folder");
                open_writer(Path::new(":memory:"), &migrations())
            })?;
        Ok(Totals { database })
    }

    pub fn catch_up(&mut self, log: &UsageLog) -> Result<(), TotalsError> {
        let files = log.files()?;
        if self.is_ahead_of(&files)? {
            self.database
                .execute_batch("DELETE FROM turns; DELETE FROM files;")?;
        }
        for path in files {
            self.read_new_lines(&path)?;
        }
        Ok(())
    }

    fn is_ahead_of(&self, files: &[std::path::PathBuf]) -> Result<bool, TotalsError> {
        let mut known = self.database.prepare("SELECT name, bytes FROM files")?;
        let known = known.query_map([], |row| Ok((row.get::<_, String>(0)?, row.get(1)?)))?;
        for file in known {
            let (name, bytes): (String, i64) = file?;
            let on_disk = files.iter().find(|path| name_of(path) == name);
            let length = match on_disk {
                Some(path) => fs::metadata(path)?.len(),
                None => 0,
            };
            if length < read(bytes) {
                return Ok(true);
            }
        }
        Ok(false)
    }

    fn read_new_lines(&mut self, path: &Path) -> Result<(), TotalsError> {
        let name = name_of(path);
        let start = self
            .database
            .query_row("SELECT bytes FROM files WHERE name = ?1", [&name], |row| {
                row.get(0).map(read)
            })
            .optional()?
            .unwrap_or_default();
        if fs::metadata(path)?.len() == start {
            return Ok(());
        }
        let added = log::read_after(path, start)?;
        let change = self.database.transaction()?;
        for line in &added.lines {
            insert(&change, line)?;
        }
        change.execute(
            "INSERT INTO files (name, bytes) VALUES (?1, ?2) \
             ON CONFLICT (name) DO UPDATE SET bytes = excluded.bytes",
            params![name, stored(added.read_to)],
        )?;
        Ok(change.commit()?)
    }

    pub fn arms(&self) -> rusqlite::Result<HashMap<ArmKey, ArmUsage>> {
        self.database.prepare(ARMS)?.query_map([], arm)?.collect()
    }

    pub fn since(&self, at: i64) -> rusqlite::Result<UsageLogSumResult> {
        Ok(UsageLogSumResult {
            agents: self.sum(AGENTS, at)?,
            bots: self.sum(BOTS, at)?,
        })
    }

    fn sum(&self, query: &str, at: i64) -> rusqlite::Result<Vec<TokensUsed>> {
        self.database
            .prepare_cached(query)?
            .query_map([at], |row| {
                Ok(TokensUsed {
                    name: row.get(0)?,
                    tokens: count(row, 1)?,
                })
            })?
            .collect()
    }
}

fn migrations() -> Migrations<'static> {
    Migrations::new(vec![M::up(include_str!("migrations/0001-turns.sql"))])
}

fn remove(cache: &Path) {
    for ending in ["", "-wal", "-shm"] {
        let _ = fs::remove_file(cache.join(format!("{DATABASE_FILE}{ending}")));
    }
}

fn name_of(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn insert(database: &Connection, line: &Line) -> rusqlite::Result<()> {
    let Some(at) = timestamp::parse(&line.at) else {
        tracing::warn!("a line of the usage log has no time");
        return Ok(());
    };
    database
        .prepare_cached(
            "INSERT INTO turns (at, session, arm, agent, bot, tokens, used, size) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        )?
        .execute(params![
            at.unix_timestamp(),
            line.session.0,
            line.arm.0,
            line.agent,
            line.bot,
            line.tokens.map(stored),
            line.used.map(stored),
            line.size.map(stored),
        ])
        .map(drop)
}

fn stored(count: u64) -> i64 {
    count.min(MOST_IN_A_LINE).cast_signed()
}

fn read(stored: i64) -> u64 {
    u64::try_from(stored).unwrap_or_default()
}

fn count(row: &Row<'_>, column: usize) -> rusqlite::Result<Option<u64>> {
    let stored: Option<i64> = row.get(column)?;
    Ok(stored.map(read))
}

fn arm(row: &Row<'_>) -> rusqlite::Result<(ArmKey, ArmUsage)> {
    let key = (SessionId(row.get(0)?), ArmId(row.get(1)?));
    let (used, size) = (count(row, 3)?, count(row, 4)?);
    let usage = ArmUsage {
        context: used.zip(size).map(|(used, size)| ContextUse { used, size }),
        tokens: count(row, 2)?,
    };
    Ok((key, usage))
}
