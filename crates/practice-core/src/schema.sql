-- Practice tracker schema, version 1.
-- Time lives on segments. A session is a container; per-tag and per-attribute
-- totals are computed from segments, splitting a segment's time evenly across
-- the pieces it is tagged with.
-- Every record has a UUID id and updated_at so a sync layer can be added later.

PRAGMA foreign_keys = ON;

CREATE TABLE IF NOT EXISTS sessions (
    id          TEXT PRIMARY KEY,
    instrument  TEXT NOT NULL CHECK (instrument IN ('guitar', 'piano')),
    started_at  TEXT NOT NULL,           -- RFC 3339 with offset
    ended_at    TEXT NOT NULL,
    notes       TEXT,
    source      TEXT NOT NULL DEFAULT 'app' CHECK (source IN ('app', 'andante-import')),
    import_key  TEXT UNIQUE,             -- stable key for idempotent imports
    created_at  TEXT NOT NULL,
    updated_at  TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS segments (
    id               TEXT PRIMARY KEY,
    session_id       TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    started_at       TEXT NOT NULL,
    ended_at         TEXT NOT NULL,
    duration_seconds INTEGER NOT NULL CHECK (duration_seconds >= 0), -- active time, excludes pauses
    notes            TEXT,
    metronome_used   INTEGER NOT NULL DEFAULT 0 CHECK (metronome_used IN (0, 1)),
    bpm              INTEGER CHECK (bpm IS NULL OR bpm BETWEEN 20 AND 400),
    created_at       TEXT NOT NULL,
    updated_at       TEXT NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_segments_session ON segments(session_id);
CREATE INDEX IF NOT EXISTS idx_segments_started ON segments(started_at);

CREATE TABLE IF NOT EXISTS tags (
    id              TEXT PRIMARY KEY,
    name            TEXT NOT NULL,
    normalized_name TEXT NOT NULL,
    instrument      TEXT CHECK (instrument IS NULL OR instrument IN ('guitar', 'piano')), -- NULL = both
    kind            TEXT NOT NULL DEFAULT 'piece' CHECK (kind IN ('piece', 'technique', 'concept', 'other')),
    practice_only   INTEGER NOT NULL DEFAULT 0 CHECK (practice_only IN (0, 1)), -- never synced to PersonalSite
    archived        INTEGER NOT NULL DEFAULT 0 CHECK (archived IN (0, 1)),
    site_id         TEXT,                -- PersonalSite piece/tag id when linked
    created_at      TEXT NOT NULL,
    updated_at      TEXT NOT NULL
);
CREATE UNIQUE INDEX IF NOT EXISTS uq_tags_name ON tags(normalized_name, IFNULL(instrument, ''));

CREATE TABLE IF NOT EXISTS segment_tags (
    segment_id TEXT NOT NULL REFERENCES segments(id) ON DELETE CASCADE,
    tag_id     TEXT NOT NULL REFERENCES tags(id) ON DELETE RESTRICT,
    PRIMARY KEY (segment_id, tag_id)
);
CREATE INDEX IF NOT EXISTS idx_segment_tags_tag ON segment_tags(tag_id);

-- Attributes are first-class, comparable dimensions: Artist, Key, Tuning, Genre, Course, ...
CREATE TABLE IF NOT EXISTS attributes (
    id         TEXT PRIMARY KEY,
    name       TEXT NOT NULL UNIQUE,
    site_id    TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS attribute_values (
    id               TEXT PRIMARY KEY,
    attribute_id     TEXT NOT NULL REFERENCES attributes(id) ON DELETE CASCADE,
    value            TEXT NOT NULL,
    normalized_value TEXT NOT NULL,
    site_id          TEXT,
    created_at       TEXT NOT NULL,
    updated_at       TEXT NOT NULL,
    UNIQUE (attribute_id, normalized_value)
);

-- A tag can carry several values of one attribute (e.g. two artists).
CREATE TABLE IF NOT EXISTS tag_attribute_values (
    tag_id             TEXT NOT NULL REFERENCES tags(id) ON DELETE CASCADE,
    attribute_value_id TEXT NOT NULL REFERENCES attribute_values(id) ON DELETE CASCADE,
    PRIMARY KEY (tag_id, attribute_value_id)
);

-- Per-segment override, e.g. "played in G this time". Replaces the tag's values
-- for that attribute on this segment.
CREATE TABLE IF NOT EXISTS segment_attribute_overrides (
    segment_id         TEXT NOT NULL REFERENCES segments(id) ON DELETE CASCADE,
    attribute_value_id TEXT NOT NULL REFERENCES attribute_values(id) ON DELETE CASCADE,
    PRIMARY KEY (segment_id, attribute_value_id)
);

CREATE TABLE IF NOT EXISTS sync_changes (
    id         TEXT PRIMARY KEY,
    entity     TEXT NOT NULL,
    entity_id  TEXT NOT NULL,
    field      TEXT NOT NULL,
    value      TEXT,
    created_at TEXT NOT NULL,
    pushed_at  TEXT
);

CREATE TABLE IF NOT EXISTS import_runs (
    id              TEXT PRIMARY KEY,
    file_name       TEXT NOT NULL,
    instrument      TEXT NOT NULL,
    row_count       INTEGER NOT NULL,
    minutes         INTEGER NOT NULL,
    inserted        INTEGER NOT NULL,
    merges_applied  INTEGER NOT NULL,
    created_at      TEXT NOT NULL
);

-- Small key/value store: the running timer (for crash recovery) and settings.
CREATE TABLE IF NOT EXISTS app_state (
    key        TEXT PRIMARY KEY,
    value      TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

-- Schema v2: a named focus (a short, ordered list of tags to practise).
CREATE TABLE IF NOT EXISTS focuses (
    id         TEXT PRIMARY KEY,
    name       TEXT NOT NULL,
    instrument TEXT CHECK (instrument IS NULL OR instrument IN ('guitar','piano')),
    started_at TEXT NOT NULL,
    ended_at   TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS focus_items (
    focus_id   TEXT NOT NULL REFERENCES focuses(id) ON DELETE CASCADE,
    tag_id     TEXT NOT NULL REFERENCES tags(id) ON DELETE RESTRICT,
    position   INTEGER NOT NULL,
    added_at   TEXT NOT NULL,
    removed_at TEXT,
    PRIMARY KEY (focus_id, tag_id)
);

-- Schema v3: saved recordings ("save the last few minutes"). The audio file lives on
-- disk; this links it to the session and the tags playing at the time.
-- `pending` marks clips from the running session, linked when it's saved.
CREATE TABLE IF NOT EXISTS clips (
    id         TEXT PRIMARY KEY,
    instrument TEXT NOT NULL CHECK (instrument IN ('guitar','piano')),
    started_at TEXT NOT NULL,
    ended_at   TEXT NOT NULL,
    path       TEXT NOT NULL,
    session_id TEXT REFERENCES sessions(id) ON DELETE SET NULL,
    pending    INTEGER NOT NULL DEFAULT 0,
    created_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS clip_tags (
    clip_id TEXT NOT NULL REFERENCES clips(id) ON DELETE CASCADE,
    tag_id  TEXT NOT NULL REFERENCES tags(id) ON DELETE CASCADE,
    PRIMARY KEY (clip_id, tag_id)
);
CREATE INDEX IF NOT EXISTS clips_session ON clips(session_id);
