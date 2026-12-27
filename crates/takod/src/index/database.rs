use std::path::Path;
use std::time::Duration;

use rusqlite::{Connection, OpenFlags};
use rusqlite_migration::{M, Migrations};

pub const BUSY_TIMEOUT: Duration = Duration::from_secs(5);

pub fn migrations() -> Migrations<'static> {
    Migrations::new(vec![M::up(include_str!("migrations/0001-indexes.sql"))])
}

#[derive(Debug)]
pub enum OpenError {
    Sqlite(rusqlite::Error),
    Migration(rusqlite_migration::Error),
}

impl std::fmt::Display for OpenError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            OpenError::Sqlite(error) => write!(formatter, "SQLite: {error}"),
            OpenError::Migration(error) => write!(formatter, "migration: {error}"),
        }
    }
}

impl From<rusqlite::Error> for OpenError {
    fn from(error: rusqlite::Error) -> OpenError {
        OpenError::Sqlite(error)
    }
}

pub fn open_writer(path: &Path, migrations: &Migrations) -> Result<Connection, OpenError> {
    let mut connection = Connection::open(path)?;
    set_pragmas(&connection)?;
    migrations
        .to_latest(&mut connection)
        .map_err(OpenError::Migration)?;
    Ok(connection)
}

pub fn open_reader(path: &Path) -> rusqlite::Result<Connection> {
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let connection = Connection::open_with_flags(path, flags)?;
    set_pragmas(&connection)?;
    Ok(connection)
}

fn set_pragmas(connection: &Connection) -> rusqlite::Result<()> {
    connection.busy_timeout(BUSY_TIMEOUT)?;
    connection.pragma_update_and_check(None, "journal_mode", "WAL", |_| Ok(()))?;
    connection.pragma_update(None, "synchronous", "NORMAL")?;
    connection.pragma_update(None, "foreign_keys", "ON")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_migrations_are_valid() {
        migrations().validate().unwrap();
    }

    #[test]
    fn a_new_database_uses_wal() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("tako.db");
        let writer = open_writer(&path, &migrations()).unwrap();
        let mode: String = writer
            .query_row("PRAGMA journal_mode", [], |row| row.get(0))
            .unwrap();
        assert_eq!(mode, "wal");
        let reader = open_reader(&path).unwrap();
        let tables: i64 = reader
            .query_row(
                "SELECT count(*) FROM sqlite_master WHERE name = 'docs_fts'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(tables, 1);
    }

    #[test]
    fn a_database_from_a_newer_tako_fails_to_open() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("tako.db");
        drop(open_writer(&path, &migrations()).unwrap());
        let newer = Connection::open(&path).unwrap();
        newer.pragma_update(None, "user_version", 99).unwrap();
        drop(newer);
        assert!(matches!(
            open_writer(&path, &migrations()),
            Err(OpenError::Migration(_))
        ));
    }
}
