//! Opening the database and applying the schema.

use chrono::Utc;
use rusqlite::{params, Connection};
use std::path::Path;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("database error: {0}")]
    Sql(#[from] rusqlite::Error),
    #[error("csv error: {0}")]
    Csv(#[from] csv::Error),
    #[error("{0}")]
    Invalid(String),
}

pub type Result<T> = std::result::Result<T, Error>;

const SCHEMA: &str = include_str!("schema.sql");
pub const SCHEMA_VERSION: i64 = 3;

/// Attributes every new database starts with. More can be added by the user.
pub const DEFAULT_ATTRIBUTES: &[&str] = &["Artist", "Key", "Tuning", "Genre", "Course"];

pub fn open(path: impl AsRef<Path>) -> Result<Connection> {
    let conn = Connection::open(path)?;
    conn.pragma_update(None, "journal_mode", "WAL")?;
    migrate(&conn)?;
    Ok(conn)
}

pub fn open_in_memory() -> Result<Connection> {
    let conn = Connection::open_in_memory()?;
    migrate(&conn)?;
    Ok(conn)
}

fn migrate(conn: &Connection) -> Result<()> {
    conn.pragma_update(None, "foreign_keys", "ON")?;
    let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if version < 1 {
        conn.execute_batch(SCHEMA)?;
        let now = now();
        for name in DEFAULT_ATTRIBUTES {
            conn.execute(
                "INSERT OR IGNORE INTO attributes (id, name, created_at, updated_at) VALUES (?1, ?2, ?3, ?3)",
                params![new_id(), name, now],
            )?;
        }
    } else if version < SCHEMA_VERSION {
        // Every statement is IF NOT EXISTS, so this only adds the new tables
        // (v2: focus, v3: clips).
        conn.execute_batch(SCHEMA)?;
    }
    if version < SCHEMA_VERSION {
        conn.pragma_update(None, "user_version", SCHEMA_VERSION)?;
    }
    Ok(())
}

pub fn now() -> String {
    Utc::now().to_rfc3339()
}

pub fn new_id() -> String {
    uuid::Uuid::new_v4().to_string()
}
