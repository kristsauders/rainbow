#![allow(clippy::missing_errors_doc)]
#![allow(clippy::must_use_candidate)]
//! SQLite schema, migrations, and story persistence.

use rainbow_core::{Story, plain_text, title_tokens};
use rusqlite::{Connection, params};
use std::path::Path;

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
        .try_into()
        .unwrap_or(i64::MAX)
}

/// T18: clean HTML entities/markup out of already stored bodies and
/// summaries once, keeping the FTS index in step. Safe to call again.
pub fn cleanup_stored_text(conn: &Connection) -> usize {
    let rows: Vec<(i64, String, String)> = match conn.prepare("SELECT id,body,summary FROM stories")
    {
        Ok(mut st) => st
            .query_map([], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                ))
            })
            .map_or_default(|it| it.filter_map(Result::ok).collect()),
        Err(_) => Vec::new(),
    };
    let mut changed = 0;
    for (id, body, summary) in rows {
        let new_body = plain_text(&body);
        let new_summary = plain_text(&summary);
        if new_body == body && new_summary == summary {
            continue;
        }
        let _ = conn.execute("DELETE FROM stories_fts WHERE rowid=?1", [id]);
        let _ = conn.execute(
            "UPDATE stories SET body=?1,summary=?2 WHERE id=?3",
            params![new_body, new_summary, id],
        );
        let _ = conn.execute(
            "INSERT INTO stories_fts(rowid,title,summary,body) SELECT id,title,summary,body FROM stories WHERE id=?1",
            [id],
        );
        changed += 1;
    }
    changed
}

/// T20: indexes live outside SCHEMA so old DBs get missing columns first.
pub fn ensure_indexes(conn: &Connection) {
    let _ = conn.execute_batch(
        "CREATE INDEX IF NOT EXISTS idx_stories_rank ON stories(significance DESC,published DESC,id DESC);
         CREATE INDEX IF NOT EXISTS idx_stories_published ON stories(published DESC);
         CREATE INDEX IF NOT EXISTS idx_stories_topic ON stories(topic, published DESC);
         CREATE INDEX IF NOT EXISTS idx_story_revisions_story ON story_revisions(story_id);
         CREATE INDEX IF NOT EXISTS idx_feedback_story ON feedback(story_id,created);
         CREATE INDEX IF NOT EXISTS idx_jobs_status ON jobs(status,lease_until);
         CREATE INDEX IF NOT EXISTS idx_jobs_kind_payload ON jobs(kind,payload,status);
         CREATE INDEX IF NOT EXISTS idx_assets_story ON assets(story_id,licensed);
         CREATE INDEX IF NOT EXISTS idx_saved_at ON saved(saved_at DESC);
         CREATE INDEX IF NOT EXISTS idx_embeddings_model ON embeddings(model);
         CREATE INDEX IF NOT EXISTS idx_story_tokens_story ON story_tokens(story_id);",
    );
}

pub fn add_story_columns(conn: &Connection) -> Result<(), String> {
    let cols: Vec<String> = conn
        .prepare("PRAGMA table_info(stories)")
        .map_err(|e| e.to_string())?
        .query_map([], |r| r.get::<_, String>(1))
        .map_err(|e| e.to_string())?
        .filter_map(Result::ok)
        .collect();
    if cols.is_empty() {
        return Ok(());
    }
    for (col, ty) in [
        ("summary", "TEXT DEFAULT ''"),
        ("body", "TEXT DEFAULT ''"),
        ("source", "TEXT DEFAULT ''"),
        ("topic", "TEXT DEFAULT 'world'"),
        ("lang", "TEXT DEFAULT 'en'"),
        ("published", "INTEGER DEFAULT 0"),
        ("significance", "INTEGER DEFAULT 0"),
        ("independent", "INTEGER DEFAULT 1"),
        ("revision", "INTEGER DEFAULT 1"),
        ("corrected", "INTEGER DEFAULT 0"),
        ("created", "INTEGER DEFAULT 0"),
    ] {
        if !cols.iter().any(|c| c == col) {
            conn.execute_batch(&format!("ALTER TABLE stories ADD COLUMN {col} {ty}"))
                .map_err(|e| format!("add stories.{col}: {e}"))?;
        }
    }
    Ok(())
}

/// Schema-cleanup pass (2026-12-31): `stories.full_text` was dead — nothing
/// ever read or wrote it (full-text presence is reported through the
/// `article_texts` lookup, fetched text displays via `display_body`), yet
/// `add_story_columns` kept re-adding it to every database. It is dropped
/// here and no longer in the add list. Runs on every migrate like the
/// add_*_columns helpers, so a database whose column was re-added by an
/// older binary (rollback) converges back to the clean schema on the next
/// open; a failed DROP leaves the file untouched (atomic DDL).
pub fn drop_dead_story_columns(conn: &Connection) -> Result<(), String> {
    let has: bool = conn
        .prepare("PRAGMA table_info(stories)")
        .map_err(|e| e.to_string())?
        .query_map([], |r| r.get::<_, String>(1))
        .map_err(|e| e.to_string())?
        .filter_map(Result::ok)
        .any(|c| c == "full_text");
    if has {
        conn.execute_batch("ALTER TABLE stories DROP COLUMN full_text")
            .map_err(|e| format!("drop stories.full_text: {e}"))?;
    }
    Ok(())
}

pub fn add_asset_columns(conn: &Connection) -> Result<(), String> {
    let cols: Vec<String> = conn
        .prepare("PRAGMA table_info(assets)")
        .map_err(|e| e.to_string())?
        .query_map([], |r| r.get::<_, String>(1))
        .map_err(|e| e.to_string())?
        .filter_map(Result::ok)
        .collect();
    if cols.is_empty() {
        return Ok(());
    }
    if !cols.iter().any(|c| c == "alt") {
        conn.execute_batch("ALTER TABLE assets ADD COLUMN alt TEXT DEFAULT ''")
            .map_err(|e| format!("add assets.alt: {e}"))?;
    }
    Ok(())
}

/// G16: `feed_visit.since` anchors the "since you were last here" digest
/// to the previous visit's composition time. Old feeds gain the column
/// without a version bump (same pattern as the other add_*_columns).
pub fn add_visit_columns(conn: &Connection) -> Result<(), String> {
    let cols: Vec<String> = conn
        .prepare("PRAGMA table_info(feed_visit)")
        .map_err(|e| e.to_string())?
        .query_map([], |r| r.get::<_, String>(1))
        .map_err(|e| e.to_string())?
        .filter_map(Result::ok)
        .collect();
    if cols.is_empty() {
        return Ok(());
    }
    if !cols.iter().any(|c| c == "since") {
        conn.execute_batch("ALTER TABLE feed_visit ADD COLUMN since INTEGER NOT NULL DEFAULT 0")
            .map_err(|e| format!("add feed_visit.since: {e}"))?;
    }
    // F18: the ordering-input fingerprint the visit was composed against,
    // so a clean visit can skip the full ranking scan when nothing changed.
    if !cols.iter().any(|c| c == "fingerprint") {
        conn.execute_batch(
            "ALTER TABLE feed_visit ADD COLUMN fingerprint TEXT NOT NULL DEFAULT ''",
        )
        .map_err(|e| format!("add feed_visit.fingerprint: {e}"))?;
    }
    Ok(())
}

/// T46/F2: WAL-safe pre-migration backup. A raw `fs::copy` of the main DB
/// loses committed frames that live only in the `-wal` file; the online
/// backup API folds the WAL into the copy and verifies it. The file is
/// removed on any error so a partial copy is never mistaken for the safety
/// copy. Chunking matches the CLI backup constants (100 pages, 1 ms yield).
const BACKUP_CHUNK_PAGES: i32 = 100;
const BACKUP_CHUNK_PAUSE: std::time::Duration = std::time::Duration::from_millis(1);

fn backup_before_migration(source: &Path, backup: &Path) -> Result<(), String> {
    let src = Connection::open(source).map_err(|e| format!("open source for backup: {e}"))?;
    let mut dst = Connection::open(backup).map_err(|e| format!("open backup file: {e}"))?;
    let result = rusqlite::backup::Backup::new(&src, &mut dst)
        .map_err(|e| format!("start backup: {e}"))
        .and_then(|b| {
            b.run_to_completion(BACKUP_CHUNK_PAGES, BACKUP_CHUNK_PAUSE, None)
                .map_err(|e| format!("run backup: {e}"))
        })
        .and_then(|()| {
            let ok: String = dst
                .query_row("PRAGMA quick_check", [], |r| r.get(0))
                .map_err(|e| format!("quick_check: {e}"))?;
            if ok != "ok" {
                return Err(format!("backup quick_check failed: {ok}"));
            }
            Ok(())
        });
    drop(dst);
    drop(src);
    if let Err(e) = result {
        let _ = std::fs::remove_file(backup);
        return Err(format!("backup before migration: {e}"));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        // T53 will centralize permissions; keep the safety copy private now.
        let _ = std::fs::set_permissions(backup, std::fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

/// W03: versioned migrations. Backs up the existing file before applying a
/// pending migration so a failure never leaves the only copy damaged.
pub fn migrate(path: &Path, conn: &Connection) -> Result<(), String> {
    let _ = conn
        .execute_batch("CREATE TABLE IF NOT EXISTS schema_version(version INTEGER PRIMARY KEY);");
    let current: i64 = conn
        .query_row(
            "SELECT COALESCE(MAX(version), 0) FROM schema_version",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0);
    // Always apply SCHEMA: every statement is IF NOT EXISTS, so this is
    // idempotent and brings databases created by older versions up to
    // the full table set (pairings, jobs, preferences, diary, candidates,
    // ...) instead of leaving them missing until the next version bump.
    // A backup is taken only when a version bump is actually pending.
    if current < SCHEMA_VERSION {
        if path.exists() {
            let backup = path.with_extension("sqlite3.pre-migration");
            backup_before_migration(path, &backup)?;
        }
        conn.execute_batch(SCHEMA)
            .map_err(|e| format!("apply schema: {e}"))?;
        // v5 replaces global page pinning with a frozen visit ordering and
        // revision-aware read memory. Old seals are intentionally dropped so
        // the first visit after deploy composes the read-aware head.
        let _ = conn.execute("DROP TABLE IF EXISTS sealed_pages", []);
        add_source_health_columns(conn)?;
        add_story_columns(conn)?;
        drop_dead_story_columns(conn)?;
        add_asset_columns(conn)?;
        add_visit_columns(conn)?;
        add_summary_timeline_column(conn)?;
        add_jobs_last_error_column(conn)?;
        add_jobs_retry_after_column(conn)?;
        add_sentence_citation_columns(conn)?;
        add_article_fts(conn)?;
        add_story_figures_table(conn)?;
        add_story_figures_spec_column(conn)?;
        add_model_usage_estimated_column(conn)?;
        ensure_indexes(conn);
        // Stories that predate the title-token index (or were inserted
        // outside insert_story) get their tokens here; cheap when the
        // index is already complete.
        backfill_story_tokens(conn)?;
        let _ = cleanup_stored_text(conn);
        conn.execute(
            "INSERT INTO schema_version(version) VALUES(?1)",
            [SCHEMA_VERSION],
        )
        .map_err(|e| format!("record version: {e}"))?;
    } else {
        conn.execute_batch(SCHEMA)
            .map_err(|e| format!("apply schema: {e}"))?;
        add_source_health_columns(conn)?;
        add_story_columns(conn)?;
        // Also on the steady-state path: an older binary (rollback) may
        // have re-added the dead column, and this converges it away.
        drop_dead_story_columns(conn)?;
        add_asset_columns(conn)?;
        add_visit_columns(conn)?;
        add_summary_timeline_column(conn)?;
        add_jobs_last_error_column(conn)?;
        add_jobs_retry_after_column(conn)?;
        add_sentence_citation_columns(conn)?;
        add_article_fts(conn)?;
        add_story_figures_table(conn)?;
        add_story_figures_spec_column(conn)?;
        add_model_usage_estimated_column(conn)?;
        ensure_indexes(conn);
        // Stories that predate the title-token index (or were inserted
        // outside insert_story) get their tokens here; cheap when the
        // index is already complete.
        backfill_story_tokens(conn)?;
    }
    Ok(())
}

pub fn add_source_health_columns(conn: &Connection) -> Result<(), String> {
    let cols: Vec<String> = conn
        .prepare("PRAGMA table_info(sources)")
        .map_err(|e| e.to_string())?
        .query_map([], |r| r.get::<_, String>(1))
        .map_err(|e| e.to_string())?
        .filter_map(Result::ok)
        .collect();
    for col in [
        "etag",
        "last_modified",
        "last_checked",
        "last_status",
        "next_retry",
        "fail_count",
        "note",
    ] {
        if !cols.iter().any(|c| c == col) {
            // Integer counters default to 0, text fields to empty string
            // (a TEXT column with DEFAULT 0 would store '0').
            let (ty, default) = if ["last_checked", "next_retry", "fail_count"].contains(&col) {
                ("INTEGER", "0")
            } else {
                ("TEXT", "''")
            };
            conn.execute(
                &format!("ALTER TABLE sources ADD COLUMN {col} {ty} DEFAULT {default}"),
                [],
            )
            .map_err(|e| format!("add sources.{col}: {e}"))?;
        }
    }
    Ok(())
}

/// v7 drops the dead `stories.full_text` column (schema-cleanup pass;
/// nothing ever read or wrote it). The drop runs on every migrate, so old
/// and new databases converge to the same schema.
pub const SCHEMA_VERSION: i64 = 7;

/// F2: idempotent `story_summaries.timeline` column for older databases
/// (new databases get it from SCHEMA). JSON array of grounded model
/// timeline entries; '[]' means none.
pub fn add_summary_timeline_column(conn: &Connection) -> Result<(), String> {
    let cols: Vec<String> = conn
        .prepare("PRAGMA table_info(story_summaries)")
        .map_err(|e| e.to_string())?
        .query_map([], |r| r.get::<_, String>(1))
        .map_err(|e| e.to_string())?
        .filter_map(Result::ok)
        .collect();
    if !cols.iter().any(|c| c == "timeline") {
        conn.execute(
            "ALTER TABLE story_summaries ADD COLUMN timeline TEXT NOT NULL DEFAULT '[]'",
            [],
        )
        .map_err(|e| format!("add story_summaries.timeline: {e}"))?;
    }
    Ok(())
}

/// Failed jobs used to be countable but not diagnosable: `last_error`
/// carries the newest failure reason written by `fail_job`.
pub fn add_jobs_last_error_column(conn: &Connection) -> Result<(), String> {
    let cols: Vec<String> = conn
        .prepare("PRAGMA table_info(jobs)")
        .map_err(|e| e.to_string())?
        .query_map([], |r| r.get::<_, String>(1))
        .map_err(|e| e.to_string())?
        .filter_map(Result::ok)
        .collect();
    if !cols.iter().any(|c| c == "last_error") {
        conn.execute("ALTER TABLE jobs ADD COLUMN last_error TEXT DEFAULT ''", [])
            .map_err(|e| format!("add jobs.last_error: {e}"))?;
    }
    Ok(())
}

/// A failing job used to re-queue immediately, so a transient fault (a
/// model eviction that returns an instant error) burned all three attempts
/// within seconds and then sat `failed` for the rest of the day. `retry_after`
/// spaces the attempts out so a later one can land once the model is back.
pub fn add_jobs_retry_after_column(conn: &Connection) -> Result<(), String> {
    let cols: Vec<String> = conn
        .prepare("PRAGMA table_info(jobs)")
        .map_err(|e| e.to_string())?
        .query_map([], |r| r.get::<_, String>(1))
        .map_err(|e| e.to_string())?
        .filter_map(Result::ok)
        .collect();
    if !cols.iter().any(|c| c == "retry_after") {
        conn.execute(
            "ALTER TABLE jobs ADD COLUMN retry_after INTEGER DEFAULT 0",
            [],
        )
        .map_err(|e| format!("add jobs.retry_after: {e}"))?;
    }
    Ok(())
}

/// Sentence-level citations (docs/proposals-sentence-citations): a JSON array
/// parallel to the rendered sentences, each `{sentence, citation_ids}` binding
/// a displayed sentence to indices of the row's aggregate `citations`. Additive
/// and backward compatible: old rows keep `[]` and render as before. Added to
/// both `story_summaries` and `story_comparisons` without a version bump (no
/// existing table is rewritten), same add-column pattern as the others.
pub fn add_sentence_citation_columns(conn: &Connection) -> Result<(), String> {
    for (table, column) in [
        ("story_summaries", "sentence_citations"),
        ("story_comparisons", "sentence_citations"),
    ] {
        let cols: Vec<String> = conn
            .prepare(&format!("PRAGMA table_info({table})"))
            .map_err(|e| e.to_string())?
            .query_map([], |r| r.get::<_, String>(1))
            .map_err(|e| e.to_string())?
            .filter_map(Result::ok)
            .collect();
        if cols.is_empty() {
            continue; // table not present yet; SCHEMA creates it
        }
        if !cols.iter().any(|c| c == column) {
            conn.execute_batch(&format!(
                "ALTER TABLE {table} ADD COLUMN {column} TEXT NOT NULL DEFAULT '[]'"
            ))
            .map_err(|e| format!("add {table}.{column}: {e}"))?;
        }
    }
    Ok(())
}

/// T48/F4: idempotent migration for the article-text search index.
/// `article_fts` is a contentless FTS5 table keyed by `rowid` = `story_id`,
/// maintained by `write_article_success` whenever full text is stored. It
/// is deliberately not external-content over `article_texts`: that would
/// break the existing external-content delete order (see `insert_story`).
pub fn add_article_fts(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(
        "CREATE VIRTUAL TABLE IF NOT EXISTS article_fts USING fts5(body, content='', contentless_delete=1);",
    )
    .map_err(|e| format!("add article_fts: {e}"))
}

/// T49/F5: idempotent migration for the worker-produced figures cache.
/// `story_figures` pins model enrichment to a story revision; the read
/// path only looks the row up and never calls a model itself.
pub fn add_story_figures_table(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS story_figures(story_id INTEGER PRIMARY KEY, revision INTEGER NOT NULL, figures TEXT NOT NULL, model TEXT NOT NULL DEFAULT '', created INTEGER NOT NULL, spec TEXT NOT NULL DEFAULT '[]');",
    )
    .map_err(|e| format!("add story_figures: {e}"))
}

/// T84: `story_figures` predates the structured chart spec. Existing
/// databases gain the column idempotently; new ones get it from the
/// CREATE TABLE above. The column rides the existing row-level retention
/// cascade (rows are deleted per `story_id`), so no cascade change is
/// needed for it.
pub fn add_story_figures_spec_column(conn: &Connection) -> Result<(), String> {
    let cols: Vec<String> = conn
        .prepare("PRAGMA table_info(story_figures)")
        .map_err(|e| e.to_string())?
        .query_map([], |r| r.get::<_, String>(1))
        .map_err(|e| e.to_string())?
        .filter_map(Result::ok)
        .collect();
    if !cols.iter().any(|c| c == "spec") {
        conn.execute(
            "ALTER TABLE story_figures ADD COLUMN spec TEXT NOT NULL DEFAULT '[]'",
            [],
        )
        .map_err(|e| format!("add story_figures.spec: {e}"))?;
    }
    Ok(())
}

/// C05: `model_usage` predates the spend estimate/actual distinction.
/// `estimated` marks rows whose cost was derived from the configured unit
/// prices because the provider reported none (actuals keep 0). Existing
/// databases gain the column idempotently; new ones get it from the
/// CREATE TABLE above.
pub fn add_model_usage_estimated_column(conn: &Connection) -> Result<(), String> {
    let cols: Vec<String> = conn
        .prepare("PRAGMA table_info(model_usage)")
        .map_err(|e| e.to_string())?
        .query_map([], |r| r.get::<_, String>(1))
        .map_err(|e| e.to_string())?
        .filter_map(Result::ok)
        .collect();
    if !cols.iter().any(|c| c == "estimated") {
        conn.execute(
            "ALTER TABLE model_usage ADD COLUMN estimated INTEGER NOT NULL DEFAULT 0",
            [],
        )
        .map_err(|e| format!("add model_usage.estimated: {e}"))?;
    }
    Ok(())
}
/// The full table set. Every statement is `IF NOT EXISTS`, so `migrate`
/// applies it idempotently on every run and new databases get the whole
/// set. C04 adds `model_usage`: per-call provider token/cost rows (never
/// prompt or response bodies) that C05's budget accounting and C10's spend
/// stats read; C05 adds its `estimated` column (a spend figure derived
/// from unit prices when the provider reports no cost, vs an actual);
/// retention/pruning of the table is still a follow-up. C11 adds
/// `ops_metrics`: the cloud build's daily route rollups (aggregate request
/// counts, latency percentiles and cache/error counts per collapsed route
/// label, retained ~14 days and bounded). The local build never writes it.
pub const SCHEMA: &str = r"
CREATE TABLE IF NOT EXISTS pairings(id INTEGER PRIMARY KEY, code_hash TEXT NOT NULL UNIQUE, label TEXT DEFAULT '', created INTEGER NOT NULL, expires INTEGER NOT NULL, revoked INTEGER DEFAULT 0);
CREATE TABLE IF NOT EXISTS sources(id INTEGER PRIMARY KEY, name TEXT NOT NULL, url TEXT NOT NULL UNIQUE, topic TEXT DEFAULT 'world', enabled INTEGER DEFAULT 1, etag TEXT DEFAULT '', last_modified TEXT DEFAULT '', last_checked INTEGER DEFAULT 0, last_status TEXT DEFAULT '', next_retry INTEGER DEFAULT 0, fail_count INTEGER DEFAULT 0, note TEXT DEFAULT '');
CREATE TABLE IF NOT EXISTS stories(id INTEGER PRIMARY KEY, url TEXT NOT NULL, title TEXT NOT NULL, summary TEXT DEFAULT '', body TEXT DEFAULT '', source TEXT DEFAULT '', topic TEXT DEFAULT 'world', lang TEXT DEFAULT 'en', published INTEGER DEFAULT 0, significance INTEGER DEFAULT 0, independent INTEGER DEFAULT 1, revision INTEGER DEFAULT 1, corrected INTEGER DEFAULT 0, created INTEGER DEFAULT 0);
CREATE UNIQUE INDEX IF NOT EXISTS idx_stories_url ON stories(url);
CREATE TABLE IF NOT EXISTS saved(story_id INTEGER PRIMARY KEY, saved_at INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS feedback(id INTEGER PRIMARY KEY, story_id INTEGER, kind TEXT, created INTEGER);
CREATE TABLE IF NOT EXISTS reads(story_id INTEGER PRIMARY KEY, revision INTEGER NOT NULL, last_at INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS seen(story_id INTEGER PRIMARY KEY, revision INTEGER NOT NULL, last_at INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS feed_visit(singleton INTEGER PRIMARY KEY CHECK(singleton=1), ids TEXT NOT NULL, created INTEGER NOT NULL, since INTEGER NOT NULL DEFAULT 0, fingerprint TEXT NOT NULL DEFAULT '');
CREATE TABLE IF NOT EXISTS story_revisions(id INTEGER PRIMARY KEY, story_id INTEGER NOT NULL, revision INTEGER NOT NULL, url TEXT NOT NULL, title TEXT NOT NULL, summary TEXT DEFAULT '', body TEXT DEFAULT '', source TEXT DEFAULT '', saved_at INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS jobs(id INTEGER PRIMARY KEY, kind TEXT NOT NULL, payload TEXT DEFAULT '', status TEXT DEFAULT 'queued', lease_owner TEXT, lease_until INTEGER DEFAULT 0, attempts INTEGER DEFAULT 0, created INTEGER DEFAULT 0, done_at INTEGER, last_error TEXT DEFAULT '', retry_after INTEGER DEFAULT 0);
CREATE TABLE IF NOT EXISTS preferences(topic TEXT PRIMARY KEY, weight INTEGER NOT NULL, updated INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS diary(id INTEGER PRIMARY KEY, version INTEGER NOT NULL, kind TEXT NOT NULL, topic TEXT DEFAULT '', prev TEXT DEFAULT '', new TEXT DEFAULT '', text TEXT NOT NULL, created INTEGER NOT NULL, undone INTEGER DEFAULT 0);
CREATE TABLE IF NOT EXISTS embeddings(model TEXT NOT NULL, story_id INTEGER NOT NULL, revision INTEGER NOT NULL, vector TEXT NOT NULL, dim INTEGER NOT NULL, created INTEGER NOT NULL, PRIMARY KEY(model, story_id));
CREATE TABLE IF NOT EXISTS assets(id INTEGER PRIMARY KEY, story_id INTEGER NOT NULL, kind TEXT NOT NULL, path TEXT NOT NULL, width INTEGER NOT NULL, height INTEGER NOT NULL, credit TEXT DEFAULT '', alt TEXT DEFAULT '', origin_url TEXT DEFAULT '', licensed INTEGER DEFAULT 0, created INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS budget_claims(task TEXT NOT NULL, day INTEGER NOT NULL, used INTEGER NOT NULL, PRIMARY KEY(task, day));
CREATE TABLE IF NOT EXISTS model_usage(id INTEGER PRIMARY KEY, task TEXT NOT NULL, story_id INTEGER NOT NULL DEFAULT 0, model TEXT NOT NULL DEFAULT '', prompt_tokens INTEGER NOT NULL DEFAULT 0, completion_tokens INTEGER NOT NULL DEFAULT 0, cost REAL, estimated INTEGER NOT NULL DEFAULT 0, created INTEGER NOT NULL DEFAULT 0);
CREATE TABLE IF NOT EXISTS ops_metrics(day INTEGER NOT NULL, route TEXT NOT NULL, requests INTEGER NOT NULL DEFAULT 0, bytes INTEGER NOT NULL DEFAULT 0, sum_ms INTEGER NOT NULL DEFAULT 0, max_ms INTEGER NOT NULL DEFAULT 0, p50_ms INTEGER NOT NULL DEFAULT 0, p95_ms INTEGER NOT NULL DEFAULT 0, cache_hits INTEGER NOT NULL DEFAULT 0, cache_misses INTEGER NOT NULL DEFAULT 0, err_4xx INTEGER NOT NULL DEFAULT 0, err_5xx INTEGER NOT NULL DEFAULT 0, PRIMARY KEY(day, route));
CREATE TABLE IF NOT EXISTS candidates(id INTEGER PRIMARY KEY, name TEXT NOT NULL, url TEXT NOT NULL UNIQUE, topic TEXT DEFAULT 'world', provenance TEXT DEFAULT '', stage TEXT NOT NULL DEFAULT 'found', created INTEGER NOT NULL, updated INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS browser_log(id INTEGER PRIMARY KEY, url TEXT NOT NULL, ok INTEGER DEFAULT 0, created INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS experiments(id INTEGER PRIMARY KEY, topic TEXT NOT NULL, delta INTEGER NOT NULL, started INTEGER NOT NULL, evaluated INTEGER DEFAULT 0, state TEXT NOT NULL DEFAULT 'live', created INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS article_texts(story_id INTEGER PRIMARY KEY, body TEXT DEFAULT '', url TEXT DEFAULT '', fetched INTEGER DEFAULT 0, error TEXT DEFAULT '');
CREATE VIRTUAL TABLE IF NOT EXISTS article_fts USING fts5(body, content='', contentless_delete=1);
CREATE TABLE IF NOT EXISTS research_runs(story_id INTEGER PRIMARY KEY, status TEXT DEFAULT 'queued', answer TEXT DEFAULT '', citations TEXT DEFAULT '[]', updated INTEGER DEFAULT 0);
CREATE TABLE IF NOT EXISTS story_summaries(story_id INTEGER PRIMARY KEY, revision INTEGER NOT NULL, body TEXT NOT NULL, model TEXT NOT NULL DEFAULT '', citations TEXT NOT NULL DEFAULT '[]', timeline TEXT NOT NULL DEFAULT '[]', sentence_citations TEXT NOT NULL DEFAULT '[]', created INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS story_comparisons(story_id INTEGER PRIMARY KEY, revision INTEGER NOT NULL, body TEXT NOT NULL, model TEXT NOT NULL DEFAULT '', citations TEXT NOT NULL DEFAULT '[]', sentence_citations TEXT NOT NULL DEFAULT '[]', created INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS story_figures(story_id INTEGER PRIMARY KEY, revision INTEGER NOT NULL, figures TEXT NOT NULL, model TEXT NOT NULL DEFAULT '', created INTEGER NOT NULL, spec TEXT NOT NULL DEFAULT '[]');
CREATE TABLE IF NOT EXISTS cluster_judgments(key TEXT PRIMARY KEY, verdict INTEGER NOT NULL, model TEXT NOT NULL DEFAULT '', created INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS maintenance(key TEXT PRIMARY KEY, value TEXT DEFAULT '');
CREATE VIRTUAL TABLE IF NOT EXISTS stories_fts USING fts5(title, summary, body, content='stories', content_rowid='id');
CREATE TABLE IF NOT EXISTS story_tokens(token TEXT NOT NULL, story_id INTEGER NOT NULL, PRIMARY KEY(token, story_id));
";

/// T72: the outcome of an `insert_story` write, so ingest can report honest
/// new/revised/unchanged counts instead of counting every successful call as
/// "stored". A URL that already exists is only a revision when the body
/// actually changed; an unchanged re-ingest is a metadata refresh.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StoryWrite {
    /// First time this URL was seen.
    New,
    /// URL existed and the body changed (a revision was bumped).
    Revised,
    /// URL existed and nothing meaningful changed.
    Unchanged,
}

pub fn insert_story(conn: &Connection, s: &Story) -> Result<StoryWrite, String> {
    // G28: the read-snapshot-upsert sequence must be serialized. Two
    // concurrent ingests (scheduler tick vs manual) that both read the
    // same stale revision would snapshot it twice and bump the revision
    // twice. BEGIN IMMEDIATE makes the second writer wait for the first
    // transaction, then re-read the new state. Callers already inside a
    // transaction keep the plain path (no nested BEGIN).
    if !conn.is_autocommit() {
        return insert_story_body(conn, s);
    }
    conn.execute_batch("BEGIN IMMEDIATE")
        .map_err(|e| format!("insert_story transaction: {e}"))?;
    let result = insert_story_body(conn, s);
    let _ = conn.execute_batch(if result.is_ok() { "COMMIT" } else { "ROLLBACK" });
    result
}

/// The codebase's thin-text line: below it a story carries no usable
/// article text (no gist, no model work). F17 uses it to tell a real
/// correction from feed degradation.
const THIN_BODY_CHARS: usize = 160;

fn insert_story_body(conn: &Connection, s: &Story) -> Result<StoryWrite, String> {
    let summary = if s.summary.is_empty() {
        s.body.chars().take(280).collect::<String>()
    } else {
        s.summary.clone()
    };
    // I04: keep the previous revision immutably before overwriting; same URL
    // only ever revises one story (syndication never adds an independent source).
    let mut corrected = s.corrected;
    let mut body_changed = false;
    let mut existed = false;
    // F17: the stored text wins when the incoming body is a far-thinner
    // stub (feed degradation, not a correction); filled in below and used
    // by the upsert instead of the incoming body/summary.
    let mut final_body = s.body.clone();
    let mut final_summary = summary.clone();
    // I05: independence is uncertain by default for copies. A distinct
    // URL carrying the same normalized body as a stored story is a
    // syndicated copy, not a second independent source; record 0 so
    // the UI never presents repetition as corroboration.
    let mut independent = s.independent;
    // T47/F3: the old title/summary feed the FTS refresh decision below;
    // a metadata-only re-ingest still has to reindex when they change.
    let mut old_title = String::new();
    let mut old_summary = String::new();
    let mut old_id: i64 = 0;
    if !s.body.trim().is_empty() {
        let norm = |t: &str| -> String {
            t.split_whitespace()
                .map(str::to_lowercase)
                .collect::<Vec<_>>()
                .join(" ")
        };
        let want = norm(&s.body);
        if let Ok(mut stmt) = conn.prepare("SELECT body FROM stories WHERE url<>?1") {
            let dup: bool = stmt
                .query_map(params![s.url], |r| r.get::<_, String>(0))
                .is_ok_and(|rows| rows.flatten().any(|b| norm(&b) == want));
            if dup {
                independent = 0;
            }
        }
    }
    if let Ok(old) = conn.query_row(
        "SELECT id,revision,url,title,summary,body,source FROM stories WHERE url=?1",
        params![s.url],
        |r| {
            Ok((
                r.get::<usize, i64>(0)?,
                r.get::<usize, i64>(1)?,
                r.get::<usize, String>(2)?,
                r.get::<usize, String>(3)?,
                r.get::<usize, String>(4)?,
                r.get::<usize, String>(5)?,
                r.get::<usize, String>(6)?,
            ))
        },
    ) {
        existed = true;
        old_id = old.0;
        old_title.clone_from(&old.3);
        old_summary.clone_from(&old.4);
        // I04: revise only when the body actually changes. An unchanged
        // re-ingest is a metadata refresh: no snapshot, no revision
        // bump, no FTS churn, no correction flag.
        // Pure whitespace/tag-boundary normalization (same words) updates
        // the stored text silently: no snapshot, no revision bump, no
        // correction flag, because the publisher changed nothing.
        let no_ws = |t: &str| t.chars().filter(|c| !c.is_whitespace()).collect::<String>();
        body_changed = no_ws(&old.5) != no_ws(&s.body);
        // F17: a far-thinner incoming body is feed degradation (a
        // link-only re-submission or a bot-check page replacing real
        // text), not a correction: keep the stored substance instead of
        // overwriting it with a stub. A mild trim — at least half the old
        // length, or either side under the thin line — still revises.
        if body_changed {
            let old_len = old.5.chars().count();
            let new_len = s.body.trim().chars().count();
            if old_len >= THIN_BODY_CHARS && new_len < THIN_BODY_CHARS && 2 * new_len < old_len {
                body_changed = false;
                final_body.clone_from(&old.5);
                final_summary.clone_from(&old.4);
            }
        }
        if body_changed {
            let _ = conn.execute("INSERT INTO story_revisions(story_id,revision,url,title,summary,body,source,saved_at) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)", params![old.0, old.1, old.2, old.3, old.4, old.5, old.6, now()]);
            // Correction propagation: a changed body means the story
            // was corrected even if the new text does not say so, and
            // stale listen segments for earlier revisions must not be
            // served.
            corrected = true;
            let _ = conn.execute(
                "DELETE FROM listen_cache WHERE key LIKE ?1",
                params![format!("{}:%", old.0)],
            );
        }
    }
    // T47/F3: the FTS index describes title+summary+body, so any of them
    // changing must reindex, not just body revisions. A title-only
    // re-ingest used to leave stale terms ranked in search. The delete
    // runs before the upsert: for an external-content table, DELETE reads
    // the old terms from the content row, so deleting after the update
    // would remove the new terms and leave stale ones indexed.
    let indexed_changed =
        !existed || body_changed || old_title != s.title || old_summary != final_summary;
    if indexed_changed && old_id > 0 {
        let _ = conn.execute("DELETE FROM stories_fts WHERE rowid=?1", params![old_id]);
    }
    // T47/F3: keep significance in step with the stored text on re-ingest.
    // The baseline score is the existing deterministic marker score,
    // recomputed from the final title/body the upsert writes (stub-degraded
    // re-ingests score the stored substance, not the thin incoming stub).
    // First inserts keep the pipeline-provided score: the parser already
    // scored the text, and fixture seeds carry curated values.
    let significance = if existed {
        rainbow_extract::score_significance(&s.title, &final_body)
    } else {
        s.significance
    };
    conn.execute("INSERT INTO stories(url,title,summary,body,source,topic,lang,published,significance,independent,revision,corrected,created) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13) ON CONFLICT(url) DO UPDATE SET title=excluded.title,summary=excluded.summary,body=excluded.body,significance=excluded.significance,independent=excluded.independent,revision=CASE WHEN ?14 THEN stories.revision+1 ELSE stories.revision END,corrected=CASE WHEN ?14 THEN excluded.corrected ELSE stories.corrected END",
        params![s.url, s.title, final_summary, final_body, s.source, s.topic, s.lang, s.published, significance, independent, s.revision, i64::from(corrected), now(), body_changed])
        .map_err(|e| e.to_string())?;
    // External-content FTS: index by the real story rowid, looked up by
    // URL after the upsert. last_insert_rowid() is unreliable on an
    // ON CONFLICT DO UPDATE, which would index the revision under the
    // previous insert's rowid and corrupt the index.
    let rowid = conn
        .query_row("SELECT id FROM stories WHERE url=?1", params![s.url], |r| {
            r.get::<usize, i64>(0)
        })
        .unwrap_or(0);
    if rowid > 0 && indexed_changed {
        // Insert the fresh index entry. The stale one was deleted above,
        // before the upsert, for the same external-content reason noted
        // there. Unchanged re-ingests skip this entirely: the entry is
        // current.
        let _ = conn.execute(
            "INSERT INTO stories_fts(rowid,title,summary,body) VALUES(?1,?2,?3,?4)",
            params![rowid, s.title, final_summary, final_body],
        );
    }
    // Keep the title-token index in step with the upsert: the title is
    // always overwritten, so refresh unconditionally (a handful of rows
    // per story; the same-event read path depends on it).
    if rowid > 0 {
        refresh_story_tokens(conn, rowid, &s.title);
    }
    // T72: report the honest outcome so ingest counts new/revised/unchanged.
    Ok(story_write_category(existed, body_changed))
}

/// T72: the honest outcome category for an `insert_story` write. First seen
/// -> New; an existing URL with a changed body -> Revised (a revision bump);
/// an existing URL with no meaningful change -> Unchanged (metadata refresh).
fn story_write_category(existed: bool, body_changed: bool) -> StoryWrite {
    if !existed {
        StoryWrite::New
    } else if body_changed {
        StoryWrite::Revised
    } else {
        StoryWrite::Unchanged
    }
}

/// Refresh one story's title tokens (insert/revision path). The
/// same-event rule needs >= 3 shared tokens, so the index answers
/// "which stories share tokens with this title"; the exact rule still
/// decides among the candidates.
pub fn refresh_story_tokens(conn: &Connection, story_id: i64, title: &str) {
    let _ = conn.execute("DELETE FROM story_tokens WHERE story_id=?1", [story_id]);
    for tok in title_tokens(title) {
        let _ = conn.execute(
            "INSERT OR IGNORE INTO story_tokens(token,story_id) VALUES(?1,?2)",
            params![tok, story_id],
        );
    }
}

/// Backfill tokens for stories that predate the index or were inserted
/// outside `insert_story`. Idempotent and cheap on a healthy DB: only
/// stories without any token row are re-tokenized (one query otherwise).
pub fn backfill_story_tokens(conn: &Connection) -> Result<usize, String> {
    let rows: Vec<(i64, String)> = conn
        .prepare(
            "SELECT id, title FROM stories WHERE id NOT IN (SELECT story_id FROM story_tokens)",
        )
        .map_err(|e| e.to_string())?
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .map_err(|e| e.to_string())?
        .filter_map(Result::ok)
        .collect();
    if rows.is_empty() {
        return Ok(0);
    }
    // One transaction, not one fsync per token: the backfill runs on
    // every open of a pre-index DB, and thousands of autocommitted
    // inserts stalled startup for minutes on a busy disk (measured
    // 2026-12-31).
    let tx = conn.unchecked_transaction().map_err(|e| e.to_string())?;
    {
        let mut st = tx
            .prepare("INSERT OR IGNORE INTO story_tokens(token,story_id) VALUES(?1,?2)")
            .map_err(|e| e.to_string())?;
        for (id, title) in &rows {
            for tok in title_tokens(title) {
                st.execute(params![tok, id]).map_err(|e| e.to_string())?;
            }
        }
    }
    tx.commit().map_err(|e| e.to_string())?;
    Ok(rows.len())
}

/// G1 (decision 2026-12-30): bound `story_revisions` growth. For every
/// story that is not saved, keep the newest `keep_full` revisions in full
/// and clear `body`/`summary` on older ones, leaving the audit trail
/// (`id`/`story_id`/`revision`/`url`/`title`/`source`/`saved_at`) intact. Revisions of
/// saved stories are never touched. Orphan revisions (their story was
/// pruned or deleted) are dropped once their own `saved_at` is older than
/// `orphan_days`; per-story prune time is not recorded, so the snapshot
/// time is the documented approximation. Idempotent: the `body<>''` guard
/// makes repeat runs cheap. Returns the pair (`stubbed`, `orphan_dropped`).
pub fn bound_story_revisions(
    conn: &Connection,
    now: i64,
    keep_full: i64,
    orphan_days: i64,
) -> Result<(usize, usize), String> {
    let stubbed = conn
        .execute(
            "UPDATE story_revisions
                SET body='', summary=''
              WHERE body <> ''
                AND story_id NOT IN (SELECT story_id FROM saved)
                AND id NOT IN (
                    SELECT id FROM story_revisions r2
                    WHERE r2.story_id = story_revisions.story_id
                    ORDER BY r2.revision DESC, r2.id DESC
                    LIMIT ?1
                )",
            params![keep_full],
        )
        .map_err(|e| e.to_string())?;
    let orphan_cutoff = now - orphan_days * 86_400;
    let dropped = conn
        .execute(
            "DELETE FROM story_revisions
              WHERE story_id NOT IN (SELECT id FROM stories)
                AND saved_at < ?1",
            params![orphan_cutoff],
        )
        .map_err(|e| e.to_string())?;
    Ok((stubbed, dropped))
}
