use std::path::Path;
use std::time::Duration;

use rusqlite::{Connection, OpenFlags};
use rusqlite_migration::{M, Migrations};

pub const BUSY_TIMEOUT: Duration = Duration::from_secs(5);

pub fn migrations() -> Migrations<'static> {
    Migrations::new(vec![
        M::up(include_str!("migrations/0001-indexes.sql")),
        M::up(include_str!("migrations/0002-notes.sql")),
    ])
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
    fn an_old_database_forgets_its_notes_so_the_next_walk_reads_them_again() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("tako.db");
        let mut old = Connection::open(&path).unwrap();
        migrations().to_version(&mut old, 1).unwrap();
        old.execute_batch(
            "INSERT INTO roots (id, path, kind, state) VALUES (1, '/home', 'tako', 'ready');
             INSERT INTO files (id, root_id, path, size, mtime_ns, hash)
             VALUES (1, 1, 'notes/keys.md', 1, 1, x'00'), (2, 1, 'memory/inbox/MEMORY.md', 1, 1, x'00');
             INSERT INTO docs (file_id, kind, title, body)
             VALUES (1, 'note', 'Keys', 'retry'), (2, 'memory', 'Inbox', 'retry');",
        )
        .unwrap();
        drop(old);
        let writer = open_writer(&path, &migrations()).unwrap();
        let count = |sql: &str| -> i64 { writer.query_row(sql, [], |row| row.get(0)).unwrap() };
        assert_eq!(count("SELECT count(*) FROM files"), 1);
        assert_eq!(count("SELECT count(*) FROM docs WHERE kind = 'note'"), 0);
        let found = "SELECT count(*) FROM docs_fts WHERE docs_fts MATCH 'retry'";
        assert_eq!(count(found), 1);
        assert_eq!(count("SELECT count(*) FROM notes"), 0);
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
