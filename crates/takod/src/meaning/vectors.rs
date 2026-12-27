use std::path::Path;

use rusqlite::{Connection, params};
use rusqlite_migration::{M, Migrations};

use crate::index::{ChunkId, OpenError, open_writer};

pub const MODEL: &str = "qwen3-embedding-0.6b.int8";

pub struct Vectors {
    db: Connection,
}

fn migrations() -> Migrations<'static> {
    Migrations::new(vec![M::up(include_str!("migrations/0001-vectors.sql"))])
}

impl Vectors {
    pub fn open(path: &Path) -> Result<Vectors, OpenError> {
        Ok(Vectors {
            db: open_writer(path, &migrations())?,
        })
    }

    pub fn save(&self, chunk: &ChunkId, vector: &[i8]) -> rusqlite::Result<()> {
        self.db.execute(
            "INSERT OR REPLACE INTO vectors (chunk_id, model, vector) VALUES (?1, ?2, ?3)",
            params![chunk.as_slice(), MODEL, as_bytes(vector)],
        )?;
        Ok(())
    }

    pub fn forget_what_left(&self, index_database: &Path) -> rusqlite::Result<usize> {
        self.db.execute(
            "ATTACH DATABASE ?1 AS code",
            [index_database.to_string_lossy()],
        )?;
        let forgotten = self.db.execute(
            "DELETE FROM vectors
             WHERE model <> ?1 OR chunk_id NOT IN (SELECT id FROM code.chunks)",
            [MODEL],
        );
        self.db.execute_batch("DETACH DATABASE code")?;
        forgotten
    }
}

fn as_bytes(vector: &[i8]) -> Vec<u8> {
    vector.iter().map(|value| value.to_ne_bytes()[0]).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_migrations_are_valid() {
        migrations().validate().unwrap();
    }
}
