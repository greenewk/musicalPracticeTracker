//! Tags and their attribute values.

use crate::db::{new_id, now, Error, Result};
use crate::normalize::normalize_name;
use crate::Instrument;
use rusqlite::{params, Connection, OptionalExtension};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TagKind {
    Piece,
    Technique,
    Concept,
    Other,
}

impl TagKind {
    pub fn as_str(self) -> &'static str {
        match self {
            TagKind::Piece => "piece",
            TagKind::Technique => "technique",
            TagKind::Concept => "concept",
            TagKind::Other => "other",
        }
    }
}

/// Find a tag by normalized name for this instrument, or create it.
pub fn get_or_create_tag(
    conn: &Connection,
    name: &str,
    instrument: Option<Instrument>,
    kind: TagKind,
) -> Result<String> {
    let name = name.trim();
    if name.is_empty() {
        return Err(Error::Invalid("tag name is empty".into()));
    }
    let norm = normalize_name(name);
    let inst = instrument.map(|i| i.as_str());
    let existing: Option<String> = conn
        .query_row(
            "SELECT id FROM tags WHERE normalized_name = ?1 AND IFNULL(instrument, '') = IFNULL(?2, '')",
            params![norm, inst],
            |r| r.get(0),
        )
        .optional()?;
    if let Some(id) = existing {
        return Ok(id);
    }
    let id = new_id();
    let now = now();
    conn.execute(
        "INSERT INTO tags (id, name, normalized_name, instrument, kind, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)",
        params![id, name, norm, inst, kind.as_str(), now],
    )?;
    Ok(id)
}

pub fn rename_tag(conn: &Connection, tag_id: &str, new_name: &str) -> Result<()> {
    let new_name = new_name.trim();
    if new_name.is_empty() {
        return Err(Error::Invalid("tag name is empty".into()));
    }
    conn.execute(
        "UPDATE tags SET name = ?2, normalized_name = ?3, updated_at = ?4 WHERE id = ?1",
        params![tag_id, new_name, normalize_name(new_name), now()],
    )?;
    Ok(())
}

/// Merge `merge_id` into `keep_id`: every segment and attribute value moves to
/// the kept tag, then the merged tag is deleted. Runs in one transaction.
pub fn merge_tags(conn: &mut Connection, keep_id: &str, merge_id: &str) -> Result<()> {
    if keep_id == merge_id {
        return Ok(());
    }
    let tx = conn.transaction()?;
    tx.execute(
        "INSERT OR IGNORE INTO segment_tags (segment_id, tag_id)
         SELECT segment_id, ?1 FROM segment_tags WHERE tag_id = ?2",
        params![keep_id, merge_id],
    )?;
    tx.execute(
        "DELETE FROM segment_tags WHERE tag_id = ?1",
        params![merge_id],
    )?;
    tx.execute(
        "INSERT OR IGNORE INTO clip_tags (clip_id, tag_id)
         SELECT clip_id, ?1 FROM clip_tags WHERE tag_id = ?2",
        params![keep_id, merge_id],
    )?;
    tx.execute(
        "INSERT OR IGNORE INTO tag_attribute_values (tag_id, attribute_value_id)
         SELECT ?1, attribute_value_id FROM tag_attribute_values WHERE tag_id = ?2",
        params![keep_id, merge_id],
    )?;
    // Kept tag was dropped from a focus the merged tag is still active in:
    // bring it back in the merged tag's place.
    tx.execute(
        "UPDATE focus_items
         SET removed_at = NULL,
             position = m.position,
             added_at = m.added_at
         FROM focus_items m
         WHERE focus_items.tag_id = ?1 AND focus_items.removed_at IS NOT NULL
           AND m.tag_id = ?2 AND m.focus_id = focus_items.focus_id
           AND m.removed_at IS NULL",
        params![keep_id, merge_id],
    )?;
    tx.execute(
        "UPDATE OR IGNORE focus_items SET tag_id = ?1 WHERE tag_id = ?2",
        params![keep_id, merge_id],
    )?;
    tx.execute(
        "DELETE FROM focus_items WHERE tag_id = ?1",
        params![merge_id],
    )?;
    tx.execute("DELETE FROM tags WHERE id = ?1", params![merge_id])?;
    tx.execute(
        "UPDATE tags SET updated_at = ?2 WHERE id = ?1",
        params![keep_id, now()],
    )?;
    tx.commit()?;
    Ok(())
}

pub fn set_kind(conn: &Connection, tag_id: &str, kind: TagKind) -> Result<()> {
    conn.execute(
        "UPDATE tags SET kind = ?2, updated_at = ?3 WHERE id = ?1",
        params![tag_id, kind.as_str(), now()],
    )?;
    Ok(())
}

pub fn set_practice_only(conn: &Connection, tag_id: &str, practice_only: bool) -> Result<()> {
    conn.execute(
        "UPDATE tags SET practice_only = ?2, updated_at = ?3 WHERE id = ?1",
        params![tag_id, practice_only, now()],
    )?;
    Ok(())
}

fn attribute_id(conn: &Connection, attribute: &str) -> Result<String> {
    conn.query_row(
        "SELECT id FROM attributes WHERE name = ?1 COLLATE NOCASE",
        params![attribute],
        |r| r.get(0),
    )
    .optional()?
    .ok_or_else(|| Error::Invalid(format!("unknown attribute: {attribute}")))
}

/// Add a new attribute dimension (for example "Capo").
pub fn create_attribute(conn: &Connection, name: &str) -> Result<String> {
    let id = new_id();
    let now = now();
    conn.execute(
        "INSERT INTO attributes (id, name, created_at, updated_at) VALUES (?1, ?2, ?3, ?3)",
        params![id, name.trim(), now],
    )?;
    Ok(id)
}

/// Find or create a value of an attribute, e.g. ("Artist", "Rev. Gary Davis").
pub fn get_or_create_value(conn: &Connection, attribute: &str, value: &str) -> Result<String> {
    let attr_id = attribute_id(conn, attribute)?;
    let norm = normalize_name(value);
    if norm.is_empty() {
        return Err(Error::Invalid("attribute value is empty".into()));
    }
    if let Some(id) = conn
        .query_row(
            "SELECT id FROM attribute_values WHERE attribute_id = ?1 AND normalized_value = ?2",
            params![attr_id, norm],
            |r| r.get::<_, String>(0),
        )
        .optional()?
    {
        return Ok(id);
    }
    let id = new_id();
    let now = now();
    conn.execute(
        "INSERT INTO attribute_values (id, attribute_id, value, normalized_value, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
        params![id, attr_id, value.trim(), norm, now],
    )?;
    Ok(id)
}

/// Attach an attribute value to a tag (a tag may hold several values per attribute).
pub fn add_tag_value(conn: &Connection, tag_id: &str, attribute: &str, value: &str) -> Result<()> {
    let value_id = get_or_create_value(conn, attribute, value)?;
    conn.execute(
        "INSERT OR IGNORE INTO tag_attribute_values (tag_id, attribute_value_id) VALUES (?1, ?2)",
        params![tag_id, value_id],
    )?;
    Ok(())
}

/// Override an attribute for a single segment, e.g. this time it was played in G.
pub fn override_segment_value(
    conn: &Connection,
    segment_id: &str,
    attribute: &str,
    value: &str,
) -> Result<()> {
    let attr_id = attribute_id(conn, attribute)?;
    let value_id = get_or_create_value(conn, attribute, value)?;
    conn.execute(
        "DELETE FROM segment_attribute_overrides WHERE segment_id = ?1 AND attribute_value_id IN
           (SELECT id FROM attribute_values WHERE attribute_id = ?2)",
        params![segment_id, attr_id],
    )?;
    conn.execute(
        "INSERT INTO segment_attribute_overrides (segment_id, attribute_value_id) VALUES (?1, ?2)",
        params![segment_id, value_id],
    )?;
    Ok(())
}

pub fn set_archived(conn: &Connection, tag_id: &str, archived: bool) -> Result<()> {
    conn.execute(
        "UPDATE tags SET archived = ?2, updated_at = ?3 WHERE id = ?1",
        params![tag_id, archived, now()],
    )?;
    Ok(())
}

pub fn set_instrument(
    conn: &Connection,
    tag_id: &str,
    instrument: Option<Instrument>,
) -> Result<()> {
    conn.execute(
        "UPDATE tags SET instrument = ?2, updated_at = ?3 WHERE id = ?1",
        params![tag_id, instrument.map(|i| i.as_str()), now()],
    )?;
    Ok(())
}

/// Replace all of a tag's values for one attribute, e.g. set Artist to
/// ["Rev. Gary Davis"]. An empty list clears the attribute.
pub fn set_tag_values(
    conn: &mut Connection,
    tag_id: &str,
    attribute: &str,
    values: &[String],
) -> Result<()> {
    let tx = conn.transaction()?;
    let attr_id = attribute_id(&tx, attribute)?;
    tx.execute(
        "DELETE FROM tag_attribute_values WHERE tag_id = ?1 AND attribute_value_id IN
           (SELECT id FROM attribute_values WHERE attribute_id = ?2)",
        params![tag_id, attr_id],
    )?;
    for v in values.iter().filter(|v| !v.trim().is_empty()) {
        add_tag_value(&tx, tag_id, attribute, v)?;
    }
    tx.execute(
        "UPDATE tags SET updated_at = ?2 WHERE id = ?1",
        params![tag_id, now()],
    )?;
    tx.commit()?;
    Ok(())
}

/// Delete a tag only if no segment or focus uses it; otherwise archive it instead.
/// Returns true if deleted.
pub fn delete_or_archive(conn: &Connection, tag_id: &str) -> Result<bool> {
    let used: i64 = conn.query_row(
        "SELECT (SELECT COUNT(*) FROM segment_tags WHERE tag_id = ?1)
              + (SELECT COUNT(*) FROM clip_tags WHERE tag_id = ?1)
              + (SELECT COUNT(*) FROM focus_items WHERE tag_id = ?1)",
        params![tag_id],
        |r| r.get(0),
    )?;
    if used == 0 {
        conn.execute("DELETE FROM tags WHERE id = ?1", params![tag_id])?;
        Ok(true)
    } else {
        // A never-played tag in a focus: drop it from the focus too.
        conn.execute(
            "UPDATE focus_items SET removed_at = ?2 WHERE tag_id = ?1 AND removed_at IS NULL
               AND NOT EXISTS (SELECT 1 FROM segment_tags WHERE tag_id = ?1)",
            params![tag_id, now()],
        )?;
        set_archived(conn, tag_id, true)?;
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::open_in_memory;

    #[test]
    fn values_replace_and_delete_rules() {
        let mut conn = open_in_memory().unwrap();
        let t =
            get_or_create_tag(&conn, "Candyman", Some(Instrument::Guitar), TagKind::Piece).unwrap();
        assert_eq!(
            get_or_create_tag(
                &conn,
                "  candyman ",
                Some(Instrument::Guitar),
                TagKind::Piece
            )
            .unwrap(),
            t
        );
        set_tag_values(
            &mut conn,
            &t,
            "Artist",
            &["Rev. Gary Davis".into(), "Mississippi John Hurt".into()],
        )
        .unwrap();
        set_tag_values(&mut conn, &t, "artist", &["Rev. Gary Davis".into()]).unwrap();
        let n: i64 = conn
            .query_row("SELECT COUNT(*) FROM tag_attribute_values", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert_eq!(n, 1);
        assert!(
            delete_or_archive(&conn, &t).unwrap(),
            "unused tag is deleted"
        );
        assert!(set_tag_values(&mut conn, "x", "Nope", &[]).is_err());
    }
}
