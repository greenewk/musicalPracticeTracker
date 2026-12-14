//! Focuses: a named, ordered list of tags Greene is working on.

use crate::db::{new_id, now, Error, Result};
use crate::Instrument;
use rusqlite::{params, Connection, Row};
use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct Focus {
    pub id: String,
    pub name: String,
    pub instrument: Option<Instrument>,
    pub started_at: String,
    pub ended_at: Option<String>,
    /// Current items in order, excluding removed ones.
    pub item_ids: Vec<String>,
}

const COLUMNS: &str = "id, name, instrument, started_at, ended_at";

fn load(conn: &Connection, row: &Row) -> Result<Focus> {
    let id: String = row.get(0)?;
    let instrument: Option<String> = row.get(2)?;
    let mut stmt = conn.prepare(
        "SELECT tag_id FROM focus_items
         WHERE focus_id = ?1 AND removed_at IS NULL ORDER BY position",
    )?;
    let item_ids = stmt
        .query_map(params![id], |r| r.get(0))?
        .collect::<rusqlite::Result<Vec<String>>>()?;
    Ok(Focus {
        name: row.get(1)?,
        instrument: instrument.as_deref().and_then(Instrument::parse),
        started_at: row.get(3)?,
        ended_at: row.get(4)?,
        id,
        item_ids,
    })
}

fn query(conn: &Connection, sql: &str, args: &[&dyn rusqlite::ToSql]) -> Result<Vec<Focus>> {
    let mut stmt = conn.prepare(sql)?;
    let mut rows = stmt.query(args)?;
    let mut out = Vec::new();
    while let Some(row) = rows.next()? {
        out.push(load(conn, row)?);
    }
    Ok(out)
}

/// The active focus that applies to this instrument (its own, or one for both).
pub fn active_focus(conn: &Connection, instrument: Instrument) -> Result<Option<Focus>> {
    let sql = format!(
        "SELECT {COLUMNS} FROM focuses
         WHERE ended_at IS NULL AND (instrument = ?1 OR instrument IS NULL)
         ORDER BY started_at DESC LIMIT 1"
    );
    Ok(query(conn, &sql, &[&instrument.as_str()])?
        .into_iter()
        .next())
}

fn clean_name(name: &str) -> Result<&str> {
    let name = name.trim();
    if name.is_empty() {
        return Err(Error::Invalid("focus name is empty".into()));
    }
    Ok(name)
}

pub fn create_focus(
    conn: &Connection,
    name: &str,
    instrument: Option<Instrument>,
    tag_ids: &[String],
) -> Result<String> {
    let name = clean_name(name)?;
    let clash: bool = match instrument {
        Some(i) => active_focus(conn, i)?.is_some(),
        None => conn.query_row(
            "SELECT EXISTS (SELECT 1 FROM focuses WHERE ended_at IS NULL)",
            [],
            |r| r.get(0),
        )?,
    };
    if clash {
        return Err(Error::Invalid(
            "this instrument already has an active focus; finish it first".into(),
        ));
    }
    let id = new_id();
    let now = now();
    conn.execute(
        "INSERT INTO focuses (id, name, instrument, started_at, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?4, ?4)",
        params![id, name, instrument.map(|i| i.as_str()), now],
    )?;
    for (pos, tag_id) in tag_ids.iter().enumerate() {
        conn.execute(
            "INSERT OR IGNORE INTO focus_items (focus_id, tag_id, position, added_at)
             VALUES (?1, ?2, ?3, ?4)",
            params![id, tag_id, pos as i64, now],
        )?;
    }
    Ok(id)
}

pub fn rename_focus(conn: &Connection, id: &str, name: &str) -> Result<()> {
    let name = clean_name(name)?;
    conn.execute(
        "UPDATE focuses SET name = ?2, updated_at = ?3 WHERE id = ?1",
        params![id, name, now()],
    )?;
    Ok(())
}

/// Replace the focus's items: order follows `tag_ids`; tags no longer listed
/// are marked removed (history kept); re-added tags come back.
pub fn set_focus_items(conn: &mut Connection, id: &str, tag_ids: &[String]) -> Result<()> {
    let tx = conn.transaction()?;
    let now = now();
    tx.execute(
        "UPDATE focus_items SET removed_at = ?2 WHERE focus_id = ?1 AND removed_at IS NULL",
        params![id, now],
    )?;
    for (pos, tag_id) in tag_ids.iter().enumerate() {
        let updated = tx.execute(
            "UPDATE focus_items SET position = ?3, removed_at = NULL
             WHERE focus_id = ?1 AND tag_id = ?2",
            params![id, tag_id, pos as i64],
        )?;
        if updated == 0 {
            tx.execute(
                "INSERT INTO focus_items (focus_id, tag_id, position, added_at)
                 VALUES (?1, ?2, ?3, ?4)",
                params![id, tag_id, pos as i64, now],
            )?;
        }
    }
    tx.execute(
        "UPDATE focuses SET updated_at = ?2 WHERE id = ?1",
        params![id, now],
    )?;
    tx.commit()?;
    Ok(())
}

pub fn finish_focus(conn: &Connection, id: &str) -> Result<()> {
    let now = now();
    conn.execute(
        "UPDATE focuses SET ended_at = ?2, updated_at = ?2 WHERE id = ?1 AND ended_at IS NULL",
        params![id, now],
    )?;
    Ok(())
}

/// Finished focuses, newest first.
pub fn past_focuses(conn: &Connection) -> Result<Vec<Focus>> {
    let sql =
        format!("SELECT {COLUMNS} FROM focuses WHERE ended_at IS NOT NULL ORDER BY ended_at DESC");
    query(conn, &sql, &[])
}
