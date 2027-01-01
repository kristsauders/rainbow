//! CLI commands (T34 step: moved out of main.rs, one module per area like
//! the G19 test split). These are the operator-facing subcommands; the
//! dispatch lives in `main`.
use super::{
    BACKUP_CHUNK_PAGES, BACKUP_CHUNK_PAUSE, Connection, DEFAULT_CONFIG_TEMPLATE, EMBEDDING_MODEL,
    MIN_FREE_KB, Path, PathBuf, STARTER_OPML, Value, active_visit, add_source_row, ask,
    atomic_write, available_kb, background_for, backup_age_days, backup_asset_paths,
    backup_assets_dir, backups_audit_cmd, bound_story_revisions, build_report, check_url,
    claim_budget, compare_reports, config_entries, data_dir, db_path, describe_pack, enqueue_job,
    err_exit, evaluate_experiment, file_size_bytes, finalize_experiment, flag_val, get_story,
    has_full_article, health_checks, install_opml, is_local_endpoint, json, load_stories_by_ids,
    load_stories_control, load_stories_learned_lite, maybe_fetch_article, model_reachability,
    model_same_set, narrowing_alarm, newest_backup_mtime, now, open_db, opml_export,
    orphaned_derived_counts, params, parse_config, prompt_for, provider_available,
    providers_from_config, quotes_for, recommend_route, reindex, related_versions_same,
    relative_time, report_import_rejects, reset_learned_state, retention_audit, run_drill,
    run_drill_archive, run_one_job, safe_asset_rel, sanitized_export, scheduler_config,
    scout_sweep, scout_transition, seed, set_maintenance_value, set_preference, set_private_mode,
    source_anomalies, start_experiment, strategy_for, tighten_private_home, try_prune_old_at,
    undo_diary, undo_experiment, unseen_stories, validate_suite, verify_backup_assets, verify_db,
    visit_page_ids, weekly_worth_it,
};
use crate::health::health_budget_line;
use crate::out_line;
use rainbow_config::redact_secret;

pub(crate) fn cmd_backup(args: &[String]) {
    let dest = args.first().cloned().unwrap_or_else(|| {
        data_dir()
            .join("backup.sqlite3")
            .to_string_lossy()
            .into_owned()
    });
    // Write to a temp file and only publish it once verified, so a partial
    // or corrupt backup is never advertised as good.
    // F21: a fresh destination directory is private; the backup file is
    // 0600 before it is published.
    if let Some(parent) = Path::new(&dest).parent()
        && std::fs::create_dir_all(parent).is_ok()
    {
        set_private_mode(parent, 0o700);
    }
    let tmp = format!("{dest}.tmp");
    let _ = std::fs::remove_file(&tmp);
    let conn = open_db();
    let mut dest_conn = Connection::open(&tmp).unwrap_or_else(|e| err_exit(&format!("{e}")));
    let result = rusqlite::backup::Backup::new(&conn, &mut dest_conn)
        .map_err(|e| e.to_string())
        .and_then(|b| {
            b.run_to_completion(BACKUP_CHUNK_PAGES, BACKUP_CHUNK_PAUSE, None)
                .map_err(|e| e.to_string())
        });
    drop(dest_conn);
    if let Err(e) = result.and_then(|()| verify_db(&tmp)) {
        let _ = std::fs::remove_file(&tmp);
        err_exit(&format!("backup failed, nothing published: {e}"));
    }
    // Snapshot referenced re-encoded assets next to the DB, staging them
    // before publishing so a missing file can never produce a half backup.
    let asset_paths =
        backup_asset_paths(&conn).unwrap_or_else(|e| err_exit(&format!("backup assets: {e}")));
    let side = backup_assets_dir(&dest);
    let tmp_side = PathBuf::from(format!("{}.tmp", side.display()));
    let _ = std::fs::remove_dir_all(&tmp_side);
    if let Err(e) = std::fs::create_dir_all(&tmp_side) {
        let _ = std::fs::remove_file(&tmp);
        err_exit(&format!("backup assets dir: {e}"));
    }
    for rel in &asset_paths {
        if !safe_asset_rel(rel) {
            let _ = std::fs::remove_file(&tmp);
            let _ = std::fs::remove_dir_all(&tmp_side);
            err_exit(&format!("backup failed: unsafe asset path {rel}"));
        }
        let from = data_dir().join("assets").join(rel);
        let to = tmp_side.join(rel);
        let copied = std::fs::read(&from).and_then(|bytes| {
            if let Some(parent) = to.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::write(&to, bytes)
        });
        if let Err(e) = copied {
            let _ = std::fs::remove_file(&tmp);
            let _ = std::fs::remove_dir_all(&tmp_side);
            err_exit(&format!("backup failed: referenced asset {rel}: {e}"));
        }
    }
    if side.exists() {
        let _ = std::fs::remove_dir_all(&side);
    }
    std::fs::rename(&tmp_side, &side).unwrap_or_else(|e| {
        let _ = std::fs::remove_file(&tmp);
        err_exit(&format!("backup assets publish: {e}"))
    });
    // F21: the published backup is private from the first byte.
    set_private_mode(Path::new(&tmp), 0o600);
    if let Err(e) = std::fs::rename(&tmp, &dest) {
        let _ = std::fs::remove_dir_all(&side);
        err_exit(&format!("backup publish: {e}"));
    }
    set_private_mode(Path::new(&dest), 0o600);
    println!(
        "Backed up to {dest} (verified, {} asset(s))",
        asset_paths.len()
    );
}

pub(crate) fn cmd_restore(args: &[String]) {
    let Some(src) = args.first() else {
        err_exit("usage: rainbow restore <backup-file>")
    };
    // Fail closed: validate the archive (and its asset sidecar) before
    // touching the live DB.
    verify_db(src).unwrap_or_else(|e| err_exit(&format!("restore refused, corrupt backup: {e}")));
    let asset_paths = verify_backup_assets(src)
        .unwrap_or_else(|e| err_exit(&format!("restore refused, incomplete backup: {e}")));
    let live = db_path();
    if live.exists() {
        let keep = live.with_extension("sqlite3.pre-restore");
        // Online backup API, not a raw file copy: committed WAL frames belong
        // in the safety snapshot too.
        let live_conn = Connection::open(&live)
            .unwrap_or_else(|e| err_exit(&format!("open live db for pre-restore: {e}")));
        let tmp = keep.with_extension("tmp");
        let _ = std::fs::remove_file(&tmp);
        let mut dest = Connection::open(&tmp)
            .unwrap_or_else(|e| err_exit(&format!("open pre-restore copy: {e}")));
        let copied = rusqlite::backup::Backup::new(&live_conn, &mut dest)
            .map_err(|e| e.to_string())
            .and_then(|b| {
                b.run_to_completion(BACKUP_CHUNK_PAGES, BACKUP_CHUNK_PAUSE, None)
                    .map_err(|e| e.to_string())
            });
        drop(dest);
        match copied {
            Ok(()) => {
                // F21: the safety snapshot is private like the rest.
                set_private_mode(&tmp, 0o600);
                std::fs::rename(&tmp, &keep)
                    .unwrap_or_else(|e| err_exit(&format!("pre-restore publish: {e}")));
                set_private_mode(&keep, 0o600);
            }
            Err(e) => {
                let _ = std::fs::remove_file(&tmp);
                err_exit(&format!("pre-restore backup: {e}"));
            }
        }
    }
    let src_conn = Connection::open(src).unwrap_or_else(|e| err_exit(&format!("{e}")));
    let mut dest = open_db();
    rusqlite::backup::Backup::new(&src_conn, &mut dest)
        .map_err(|e| e.to_string())
        .and_then(|b| {
            b.run_to_completion(BACKUP_CHUNK_PAGES, BACKUP_CHUNK_PAUSE, None)
                .map_err(|e| e.to_string())
        })
        .unwrap_or_else(|e| err_exit(&format!("restore: {e}")));
    if !asset_paths.is_empty() {
        let side = backup_assets_dir(src);
        let dest_assets = data_dir().join("assets");
        std::fs::create_dir_all(&dest_assets)
            .unwrap_or_else(|e| err_exit(&format!("restore assets dir: {e}")));
        for rel in &asset_paths {
            let from = side.join(rel);
            let to = dest_assets.join(rel);
            if let Some(parent) = to.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            std::fs::copy(&from, &to)
                .unwrap_or_else(|e| err_exit(&format!("restore asset {rel}: {e}")));
        }
    }
    println!(
        "Restored from {src} (current DB kept as .pre-restore, {} asset(s))",
        asset_paths.len()
    );
}

pub(crate) fn cmd_drill(args: &[String]) {
    if let Some(path) = args.first() {
        match run_drill_archive(path) {
            Ok((count, assets)) => println!(
                "drill ok: archive verified, restore kept {count} stories and {assets} assets"
            ),
            Err(e) => err_exit(&format!("drill failed: {e}")),
        }
        return;
    }
    let conn = open_db();
    match run_drill(&conn) {
        Ok(count) => println!("drill ok: backup verified, restore round-trip kept {count} stories"),
        Err(e) => err_exit(&format!("drill failed: {e}")),
    }
}

pub(crate) fn cmd_export_data() {
    let conn = open_db();
    println!("{}", sanitized_export(&conn));
}

pub(crate) fn cmd_doctor(args: &[String]) {
    let conn = open_db();
    let n: i64 = conn
        .query_row("SELECT COUNT(*) FROM stories", [], |r| {
            r.get::<usize, i64>(0)
        })
        .unwrap_or(0);
    let s: i64 = conn
        .query_row("SELECT COUNT(*) FROM sources", [], |r| {
            r.get::<usize, i64>(0)
        })
        .unwrap_or(0);
    let fts5: String = conn
        .query_row("SELECT sqlite_version()", [], |r| r.get::<usize, String>(0))
        .unwrap_or_default();
    let ver: i64 = conn
        .query_row(
            "SELECT COALESCE(MAX(version),0) FROM schema_version",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0);
    let ok_sources: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM sources WHERE last_status IN ('ok','not-modified')",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0);
    let err_sources: i64 = conn
        .query_row("SELECT COUNT(*) FROM sources WHERE enabled=1 AND last_checked>0 AND last_status NOT IN ('ok','not-modified')", [], |r| r.get(0))
        .unwrap_or(0);
    let entries = config_entries();
    let (sched_on, iv, rf) = scheduler_config(&entries);
    let (_, unknown) =
        parse_config(&std::fs::read_to_string(data_dir().join("config.toml")).unwrap_or_default());
    let model_tasks = doctor_model_tasks(&entries);
    let free_mb = available_kb(&data_dir()).map_or(-1, |kb| kb / 1024);
    if args.iter().any(|a| a == "--json") {
        // T76: machine-readable health for scripts — the same fields the
        // text lines report, nothing more. No reading data, titles or
        // personal details.
        let mut m = serde_json::Map::new();
        m.insert("db".into(), db_path().display().to_string().into());
        m.insert("stories".into(), n.into());
        m.insert("sources".into(), s.into());
        m.insert("fts5".into(), fts5.into());
        m.insert("schema_version".into(), ver.into());
        m.insert("sources_healthy".into(), ok_sources.into());
        m.insert("sources_errors".into(), err_sources.into());
        m.insert(
            "scheduler".into(),
            Value::String(if sched_on { "on" } else { "off" }.into()),
        );
        m.insert("scheduler_interval_secs".into(), iv.into());
        m.insert("visit_refresh_secs".into(), rf.into());
        m.insert(
            "model_tasks".into(),
            Value::Array(
                model_tasks
                    .iter()
                    .map(|t| Value::String((*t).into()))
                    .collect(),
            ),
        );
        m.insert(
            "config_unknown".into(),
            Value::Array(unknown.iter().map(|k| Value::String(k.clone())).collect()),
        );
        m.insert("disk_free_mb".into(), free_mb.into());
        println!("{}", Value::Object(m));
        return;
    }
    out_line!(
        "db={} stories={n} sources={s} fts5={fts5}",
        db_path().display()
    );
    out_line!("schema_version={ver}");
    out_line!("sources_healthy={ok_sources}/{s} errors={err_sources}");
    out_line!(
        "scheduler={} interval_secs={iv} visit_refresh_secs={rf}",
        if sched_on { "on" } else { "off" }
    );
    out_line!(
        "model_tasks={}",
        if model_tasks.is_empty() {
            "none (extractive)".to_string()
        } else {
            model_tasks.join(",")
        }
    );
    if !unknown.is_empty() {
        out_line!("config_unknown={}", unknown.join(","));
    }
    out_line!("disk_free_mb={free_mb}");
    out_line!("ok: local server needs no credentials; model providers are optional.");
}

/// T76: the tasks whose configured strategy is `model` with a reachable
/// provider; empty means everything runs extractive.
fn doctor_model_tasks(entries: &[(String, String)]) -> Vec<&'static str> {
    let mut model_tasks: Vec<&'static str> = Vec::new();
    for task in [
        "ask",
        "research",
        "figures",
        "summary",
        "comparison",
        "cluster",
    ] {
        if strategy_for(entries, task) == "model" && provider_available(entries, task) {
            model_tasks.push(task);
        }
    }
    model_tasks
}

pub(crate) fn cmd_health() {
    let conn = open_db();
    let now = now();
    let issues = health_checks(&conn, now);
    let count = |sql: &str| -> i64 { conn.query_row(sql, [], |r| r.get(0)).unwrap_or(0) };
    let stories = count("SELECT COUNT(*) FROM stories");
    let recent_24h = count(&format!(
        "SELECT COUNT(*) FROM stories WHERE published > {}",
        now - 86_400
    ));
    let recent_7d = count(&format!(
        "SELECT COUNT(*) FROM stories WHERE published > {}",
        now - 7 * 86_400
    ));
    // Fixture sources are synthetic and never fetched, so they are left out
    // of the healthy-source counts to keep the ratio meaningful.
    let enabled_sources = count(
        "SELECT COUNT(*) FROM sources WHERE enabled=1 AND url NOT LIKE '%fixture.rainbow.local%'",
    );
    let healthy_sources = count(
        "SELECT COUNT(*) FROM sources WHERE enabled=1 AND url NOT LIKE '%fixture.rainbow.local%' AND last_status IN ('ok','not-modified')",
    );
    let jobs_queued = count("SELECT COUNT(*) FROM jobs WHERE status='queued'");
    // Queued jobs whose retry backoff window has not passed yet: a rising
    // count here alongside last_error reasons means recent transient faults
    // (e.g. model eviction) are being spaced out instead of re-run at once.
    let jobs_backing_off = count(&format!(
        "SELECT COUNT(*) FROM jobs WHERE status='queued' AND retry_after > {now}"
    ));
    let jobs_leased = count("SELECT COUNT(*) FROM jobs WHERE status='leased'");
    // T61/F32: informational retry-spend signal; changes no accounting.
    let failed_attempts_24h = count(&format!(
        "SELECT COALESCE(SUM(attempts),0) FROM jobs WHERE status='failed' AND done_at > {}",
        now - 86_400
    ));
    let free_mb = available_kb(&data_dir()).map_or(-1, |kb| kb / 1024);
    let (rev_rows, rev_bytes): (i64, i64) = conn
        .query_row(
            "SELECT COUNT(*), COALESCE(SUM(LENGTH(body)+LENGTH(summary)),0) FROM story_revisions",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .unwrap_or((0, 0));
    out_line!("rainbow health @ {}", relative_time(now, now));
    out_line!(
        "stories={stories} (24h={recent_24h}, 7d={recent_7d}) sources_healthy={healthy_sources}/{enabled_sources} jobs queued={jobs_queued} backing_off={jobs_backing_off} leased={jobs_leased} failed_attempts_24h={failed_attempts_24h} disk_free_mb={free_mb} revisions={rev_rows} rev_body_bytes={rev_bytes}"
    );
    // G18: storage, backup freshness and model reachability lines.
    let db_mb = file_size_bytes(&db_path()).map_or(0, |b| b / 1_048_576);
    let wal_mb =
        file_size_bytes(&db_path().with_extension("sqlite3-wal")).map_or(0, |b| b / 1_048_576);
    let backup_txt = match newest_backup_mtime(&data_dir()).and_then(|mt| backup_age_days(now, mt))
    {
        Some(age) => format!("{age}d ago"),
        None => "never".to_string(),
    };
    let entries = config_entries();
    out_line!(
        "db_mb={db_mb} wal_mb={wal_mb} newest_backup={backup_txt} model_endpoint={}",
        model_reachability(&entries)
    );
    // Today's model budget usage per task (used/limit); an exhausted
    // budget already warns via health_budget_issues, this shows headroom.
    if let Some(line) = health_budget_line(&conn, &entries, now) {
        out_line!("model budgets today: {line}");
    }
    // H1: per-source feed anomalies (shared/missing item links) also show
    // here; they clear on the next clean fetch of each source.
    if let Ok(mut st) =
        conn.prepare("SELECT name, note FROM sources WHERE note <> '' ORDER BY name")
        && let Ok(rows) = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
    {
        for (name, note) in rows.flatten() {
            out_line!("source note {name}: {note}");
        }
    }
    // Failed jobs used to be countable but not diagnosable; each kind that
    // failed in the last 24h shows its count and the newest recorded reason.
    emit_job_failure_lines(&conn, now);
    if issues.is_empty() {
        out_line!("issues: none");
        return;
    }
    out_line!("issues ({}):", issues.len());
    for i in &issues {
        out_line!("  [{}] {}: {}", i.severity, i.area, i.message);
    }
    if issues.iter().any(|i| i.severity == "error") {
        std::process::exit(1);
    }
}

/// T61: per-kind job failures in the last 24h with the newest recorded
/// reason. Extracted from `cmd_health` to keep that command under the line
/// budget; behaviour is unchanged.
fn emit_job_failure_lines(conn: &Connection, now: i64) {
    let failed_kinds: Vec<(String, i64)> = conn
        .prepare(
            "SELECT kind, COUNT(*) FROM jobs WHERE status='failed' AND created > ?1 GROUP BY kind ORDER BY COUNT(*) DESC",
        )
        .map_err(|_| ())
        .and_then(|mut st| {
            st.query_map([now - 86_400], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))
                .map(|rows| rows.filter_map(Result::ok).collect())
                .map_err(|_| ())
        })
        .unwrap_or_default();
    for (kind, n) in failed_kinds {
        let err: String = conn
            .query_row(
                "SELECT last_error FROM jobs WHERE kind=?1 AND status='failed' ORDER BY id DESC LIMIT 1",
                params![kind],
                |r| r.get(0),
            )
            .unwrap_or_default();
        let err = if err.is_empty() {
            "none".to_string()
        } else {
            err
        };
        out_line!("job failures 24h: {kind}={n} latest_error={err}");
    }
}

/// C07: under the cloud feature an endpoint on the compiled allowlist is
/// the cloud's provider (the posture gate has already verified it before
/// validate runs); in the local build every remote endpoint stays refused.
#[cfg(feature = "cloud")]
fn cloud_provider_label(endpoint: &str) -> bool {
    rainbow_llm::remote::is_openrouter_endpoint(endpoint)
}

#[cfg(not(feature = "cloud"))]
fn cloud_provider_label(_endpoint: &str) -> bool {
    false
}

pub(crate) fn cmd_validate() {
    let path = data_dir().join("config.toml");
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    let (entries, unknown) = parse_config(&text);
    if text.is_empty() {
        out_line!("ok: no config.toml yet; defaults apply (init writes one).");
        return;
    }
    // C01: the profile key selects the build posture. An invalid value is
    // a config error like an unknown key; the local build accepts either
    // value (cloud-plan.md §3.1), the cloud binary's own gate refuses
    // anything but `profile = "cloud"` before validate even runs.
    match rainbow_config::profile(&entries) {
        Ok(p) => out_line!("profile: {p}"),
        Err(e) => {
            eprintln!("profile: {e}");
            std::process::exit(2);
        }
    }
    for (k, v) in &entries {
        out_line!("{k} = {}", redact_secret(k, v));
    }
    for pr in providers_from_config(&entries) {
        // C07: under the cloud gate every endpoint is already verified to
        // be the allowlisted remote, so validate labels it as the cloud
        // provider instead of calling it refused. The local build keeps
        // the loopback-only wording.
        let kind = if is_local_endpoint(&pr.endpoint) {
            "local"
        } else if cloud_provider_label(&pr.endpoint) {
            "remote (allowlisted cloud provider)"
        } else {
            "remote (refused for model output; extractive fallback)"
        };
        out_line!(
            "provider {}: {} ({}, {})",
            pr.task,
            redact_secret("endpoint", &pr.endpoint),
            kind,
            pr.policy
        );
    }
    for task in [
        "ask",
        "research",
        "figures",
        "summary",
        "comparison",
        "cluster",
    ] {
        if let Some((v, _)) = prompt_for(task) {
            let model_on =
                strategy_for(&entries, task) == "model" && provider_available(&entries, task);
            out_line!(
                "prompt {task}: {v} (provider {}; strategy {} => {})",
                if provider_available(&entries, task) {
                    "available"
                } else {
                    "unavailable"
                },
                strategy_for(&entries, task),
                if model_on {
                    "model output with extractive fallback"
                } else {
                    "extractive only"
                }
            );
        }
    }
    if !unknown.is_empty() {
        for k in &unknown {
            eprintln!(
                "unknown config key: {k} - remove it or fix the name (known: ui.theme, ui.layout, ingest.max_per_feed, ingest.timeout_secs)"
            );
        }
        std::process::exit(2);
    }
    out_line!(
        "ok: config valid ({} known keys, secrets redacted)",
        entries.len()
    );
}

pub(crate) fn cmd_maintain(args: &[String]) {
    if args.first().map(String::as_str) == Some("health") {
        let conn = open_db();
        let anomalies = source_anomalies(&conn, now());
        if anomalies.is_empty() {
            println!("no source anomalies");
        }
        for (name, recent, baseline) in anomalies {
            println!("anomaly: {name} recent={recent} baseline/day={baseline:.1}");
        }
        return;
    }
    if args.first().map(String::as_str) == Some("disk") {
        match available_kb(&data_dir()) {
            Some(kb) => println!("free={kb} KiB (write floor {MIN_FREE_KB} KiB)"),
            None => println!("free=unknown (df unavailable); writes blocked (fail-closed)"),
        }
        return;
    }
    if args.first().map(String::as_str) == Some("audit") {
        let Ok(days) = args.get(1).map_or("", String::as_str).parse::<i64>() else {
            eprintln!("days must be an integer");
            std::process::exit(2);
        };
        let conn = open_db();
        let (old, saved, revs, orphans) = retention_audit(&conn, now(), days);
        println!("older than {days} days: {old} stories ({saved} saved)");
        println!("prior revisions retained: {revs}");
        println!("orphaned revisions (story pruned): {orphans}");
        let (judgments, listen, pairings) = orphaned_derived_counts(&conn, now());
        println!(
            "orphaned derived rows (swept daily): judgments={judgments} listen_cache={listen} expired_pairings={pairings}"
        );
        return;
    }
    if args.first().map(String::as_str) == Some("backups-audit") {
        backups_audit_cmd(args);
        return;
    }
    if args.first().map(String::as_str) == Some("vacuum") {
        // Nightly compaction (architecture §9), after prune/backup.
        let conn = open_db();
        conn.execute_batch("VACUUM")
            .unwrap_or_else(|e| err_exit(&format!("vacuum: {e}")));
        println!("vacuum ok");
        return;
    }
    if args.first().map(String::as_str) == Some("revisions") {
        // G1: manual bound pass (newest 5 full, older stubbed, saved kept,
        // orphans older than 30 days dropped). Also records the daily gate
        // so the scheduler does not repeat the same day.
        let conn = open_db();
        let ts = now();
        match bound_story_revisions(&conn, ts, 5, 30) {
            Ok((stubbed, dropped)) => {
                println!("revision bounding: stubbed={stubbed} orphan_dropped={dropped}");
                if !set_maintenance_value(&conn, "last_revision_bound", &ts.to_string()) {
                    eprintln!("revision bounding: could not record last_revision_bound");
                }
            }
            Err(e) => err_exit(&format!("revision bounding failed: {e}")),
        }
        return;
    }
    if args.first().map(String::as_str) == Some("permissions") {
        // T53/F21 repair: tighten the home (dirs 0700, private data files
        // 0600) without deleting or loosening anything.
        let n = tighten_private_home();
        println!(
            "permissions: tightened {n} path(s) under {}",
            data_dir().display()
        );
        return;
    }
    if args.first().map(String::as_str) != Some("prune") {
        eprintln!(
            "usage: rainbow maintain prune <days> | revisions | health | disk | audit <days> | backups-audit [--prune-older-than <days>] | vacuum | permissions"
        );
        std::process::exit(2);
    }
    let Ok(days) = args.get(1).map_or("", String::as_str).parse::<i64>() else {
        eprintln!("days must be an integer");
        std::process::exit(2);
    };
    let conn = open_db();
    match try_prune_old_at(&conn, days, now()) {
        Ok(n) => println!("pruned {n} stories older than {days} days (saved kept)"),
        Err(e) => err_exit(&format!("prune failed: {e}")),
    }
}

pub(crate) fn cmd_budget(args: &[String]) {
    let Some(task) = args.first() else {
        eprintln!("usage: rainbow budget <task> <limit>");
        err_exit("missing task");
    };
    let Some(limit) = args.get(1).and_then(|s| s.parse::<i64>().ok()) else {
        eprintln!("usage: rainbow budget <task> <limit>");
        err_exit("missing limit");
    };
    let conn = open_db();
    match claim_budget(&conn, task, limit, now()) {
        Some(used) => println!("budget {task}: claim {used} of {limit}"),
        None => err_exit(&format!("budget {task}: limit {limit} reached")),
    }
}

pub(crate) fn cmd_drift() {
    let conn = open_db();
    match narrowing_alarm(&conn) {
        Some(a) => println!("{a}"),
        None => println!("no drift alarm"),
    }
}

/// C10: `rainbow-cloud admin stats` - the human summary of the ops
/// numbers, straight from the local database, so it works over SSH
/// without the admin listener (cloud-plan.md §9). Aggregate numbers
/// only: no IP, no reader data, no secrets; the in-memory route/uptime
/// numbers live on the loopback admin port, and the hint at the end says
/// where. C11 adds the persisted route rollups (SQLite `ops_metrics`) and
/// the `admin logs` helper. Cloud-only (the dispatch arm is feature-gated).
#[cfg(feature = "cloud")]
pub(crate) fn cmd_admin(args: &[String]) {
    match args.first().map(String::as_str) {
        Some("stats") => cmd_admin_stats(),
        Some("logs") => cmd_admin_logs(&args[1..]),
        _ => {
            eprintln!("usage: rainbow-cloud admin stats | logs [count]");
            err_exit("unknown admin subcommand");
        }
    }
}

/// C11: `rainbow-cloud admin logs [count]` - the optional wrapper over the
/// journald-visible log stream (cloud-plan.md §9). The service's stderr IS
/// the JSON log stream (redacted, capped by the deploy unit's journald
/// limits), so the helper tails it through `journalctl`. Without systemd
/// (a dev host, a container) it says so plainly: the same lines stream to
/// the terminal when `rainbow-cloud serve` runs in it. Nothing is sent
/// off-box; nothing is read beyond the local journal.
#[cfg(feature = "cloud")]
fn cmd_admin_logs(args: &[String]) {
    let count = match args.first() {
        None => 50,
        Some(raw) => match raw.parse::<u32>() {
            Ok(n) if (1..=1000).contains(&n) => n,
            _ => {
                eprintln!("usage: rainbow-cloud admin logs [count 1..=1000]");
                err_exit("invalid log count");
            }
        },
    };
    if let Ok(status) = std::process::Command::new("journalctl")
        .args([
            "-u",
            "rainbow-cloud",
            "-n",
            &count.to_string(),
            "--no-pager",
        ])
        .status()
    {
        if let Some(code) = status.code() {
            std::process::exit(code);
        }
        std::process::exit(1);
    }
    println!("rainbow-cloud: journalctl is not available here.");
    println!(
        "the service logs JSON lines to stderr (the deploy unit caps journald: \
         SystemMaxUse=100M, MaxRetentionSec=14day); run `rainbow-cloud serve` in a \
         terminal to watch the same lines directly."
    );
    std::process::exit(1);
}

#[cfg(feature = "cloud")]
fn cmd_admin_stats() {
    let conn = open_db();
    let entries = config_entries();
    let now_ts = now();
    let t = super::budget::budget_telemetry_json(&conn, &entries, now_ts);
    let (calls, prompt, completion) = super::admin::provider_month_summary(&conn, now_ts);
    let port = super::admin::admin_port(&entries);
    let money = |key: &str| t[key].as_f64().unwrap_or(0.0);
    let num = |key: &str| t[key].as_i64().unwrap_or(0);
    println!("version: {}", env!("CARGO_PKG_VERSION"));
    println!(
        "budget (summary): month spend ${:.2} of ${:.2} cap ({:.1}% used) - state {}",
        money("month_spend_usd"),
        money("monthly_cap_usd"),
        money("percent_used"),
        t["state"].as_str().unwrap_or("ok"),
    );
    println!(
        "  today: {} call(s), ${:.2} spent; daily budget {}/{}",
        num("today_calls"),
        money("today_spend_usd"),
        num("daily_budget_used"),
        num("daily_budget_limit"),
    );
    println!(
        "  gists: {} total, {} extractive ({:.1}% fallback); backlog awaiting a model gist: {}",
        num("gists_total"),
        num("gists_extractive"),
        money("fallback_rate"),
        num("gist_backlog"),
    );
    println!(
        "provider: {calls} call(s) this month, {prompt} prompt + {completion} completion tokens"
    );
    let queued: i64 = conn
        .query_row("SELECT COUNT(*) FROM jobs WHERE status='queued'", [], |r| {
            r.get(0)
        })
        .unwrap_or(0);
    let leased: i64 = conn
        .query_row("SELECT COUNT(*) FROM jobs WHERE status='leased'", [], |r| {
            r.get(0)
        })
        .unwrap_or(0);
    let stuck: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM jobs WHERE status='leased' AND lease_until < ?1",
            params![now_ts - 120],
            |r| r.get(0),
        )
        .unwrap_or(0);
    let failed: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM jobs WHERE status='failed' AND COALESCE(done_at,created) > ?1",
            params![now_ts - 86_400],
            |r| r.get(0),
        )
        .unwrap_or(0);
    println!(
        "jobs: {queued} queued, {leased} leased ({stuck} stuck past expiry), {failed} failed in the last 24h"
    );
    let last_ingest: Option<i64> = conn
        .query_row("SELECT MAX(published) FROM stories", [], |r| {
            r.get::<_, Option<i64>>(0)
        })
        .unwrap_or(None);
    println!(
        "last ingest: {}",
        last_ingest.map_or_else(|| "never".to_string(), |ts| relative_time(ts, now_ts))
    );
    let assets: i64 = conn
        .query_row("SELECT COUNT(*) FROM assets", [], |r| r.get(0))
        .unwrap_or(0);
    println!("assets: {assets} (the cloud build serves no images)");
    let db_bytes = std::fs::metadata(db_path()).map_or(0, |m| m.len());
    println!("database: {db_bytes} bytes");
    let errors = super::admin::recent_errors(10);
    if errors.is_empty() {
        println!("recent errors: none");
    } else {
        println!("recent errors:");
        for (ts, code) in errors {
            println!("  {}: {code}", relative_time(ts, now_ts));
        }
    }
    // C11: the persisted route rollups (SQLite `ops_metrics`, retained
    // ~14 days). The DB-backed view for SSH; the live in-memory counters
    // stay on the admin port. Aggregate labels only - no reader data.
    print_route_rollups(&conn);
    println!(
        "route latency and uptime live on the admin port (loopback only): ssh -L {port}:127.0.0.1:{port} <host>, then curl http://127.0.0.1:{port}/admin/stats"
    );
}

/// C11: the daily route rollups, one line per route (busiest first, top
/// 8) plus the window's day count. Rows older than the retention window
/// are pruned by the rollup itself, so this reads whatever is on the box.
#[cfg(feature = "cloud")]
fn print_route_rollups(conn: &Connection) {
    let days: i64 = conn
        .query_row("SELECT COUNT(DISTINCT day) FROM ops_metrics", [], |r| {
            r.get(0)
        })
        .unwrap_or(0);
    if days == 0 {
        println!(
            "route rollups: none yet (the first daily rollup lands at the UTC day turn or a graceful stop)"
        );
        return;
    }
    let Ok(mut st) = conn.prepare(
        "SELECT route, SUM(requests), COALESCE(SUM(bytes),0), MAX(max_ms), COALESCE(SUM(cache_hits),0), COALESCE(SUM(cache_misses),0) \
         FROM ops_metrics GROUP BY route ORDER BY SUM(requests) DESC, route LIMIT 8",
    ) else {
        return;
    };
    println!("route rollups (SQLite ops_metrics, {days} day(s), retained ~14):");
    let rows = st
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, i64>(2)?,
                r.get::<_, i64>(3)?,
                r.get::<_, i64>(4)?,
                r.get::<_, i64>(5)?,
            ))
        })
        .map_or_default(|it| it.filter_map(Result::ok).collect::<Vec<_>>());
    for (route, requests, bytes, max_ms, hits, misses) in rows {
        let total = hits.saturating_add(misses);
        let hit_pct = if total > 0 { hits * 100 / total } else { 0 };
        println!(
            "  {route}: {requests} request(s), {bytes} bytes, max {max_ms} ms, cache hit {hit_pct}%"
        );
    }
}

/// Read-only timing of the feed's hot in-memory functions on the current
/// store. Used by `scripts/perf_scale_check.sh`; prints median milliseconds.
pub(crate) fn cmd_bench(args: &[String]) {
    let n: usize = args
        .first()
        .and_then(|s| s.parse().ok())
        .unwrap_or(10)
        .clamp(1, 100);
    let conn = open_db();
    let median = |mut v: Vec<f64>| -> f64 {
        v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        v[v.len() / 2]
    };
    let mut lite = Vec::new();
    let mut unseen = Vec::new();
    let mut page2 = Vec::new();
    // Story-page read-path components (T37 follow-up, 2026-12-31): the
    // story page assembles per-request panels; timing each piece in
    // process separates store-size scans from fixed page work.
    let story = conn
        .query_row(
            "SELECT id FROM stories ORDER BY significance DESC, published DESC, id DESC LIMIT 1",
            [],
            |r| r.get::<_, i64>(0),
        )
        .ok();
    let mut s_same = Vec::new();
    let mut s_related = Vec::new();
    let mut s_quotes = Vec::new();
    let mut s_background = Vec::new();
    for _ in 0..n {
        let t = std::time::Instant::now();
        let rows = load_stories_learned_lite(&conn);
        lite.push(t.elapsed().as_secs_f64() * 1000.0);
        std::hint::black_box(rows.len());
        let t = std::time::Instant::now();
        let rows = unseen_stories(&conn);
        unseen.push(t.elapsed().as_secs_f64() * 1000.0);
        std::hint::black_box(rows.len());
        let t = std::time::Instant::now();
        let ids = active_visit(&conn).map_or_else(Vec::new, |(ids, _)| visit_page_ids(&ids, 2));
        let rows = load_stories_by_ids(&conn, &ids);
        page2.push(t.elapsed().as_secs_f64() * 1000.0);
        std::hint::black_box(rows.len());
        if let Some(id) = story
            && let Some(s) = get_story(&conn, id)
        {
            let t = std::time::Instant::now();
            let same = model_same_set(&conn);
            s_same.push(t.elapsed().as_secs_f64() * 1000.0);
            std::hint::black_box(same.len());
            let t = std::time::Instant::now();
            let rel = related_versions_same(&conn, &s, &same);
            s_related.push(t.elapsed().as_secs_f64() * 1000.0);
            std::hint::black_box(rel.len());
            let t = std::time::Instant::now();
            let q = quotes_for(&conn, &s);
            s_quotes.push(t.elapsed().as_secs_f64() * 1000.0);
            std::hint::black_box(q.len());
            let t = std::time::Instant::now();
            let bg = background_for(&conn, &s, &same);
            s_background.push(t.elapsed().as_secs_f64() * 1000.0);
            std::hint::black_box(bg.len());
        }
    }
    println!("bench ({n} iterations, median ms)");
    println!("  load_stories_learned_lite: {:.2}", median(lite));
    println!("  unseen_stories+dedupe:     {:.2}", median(unseen));
    println!("  visit page-2 load:         {:.2}", median(page2));
    if !s_same.is_empty() {
        println!("  story: model_same_set:      {:.2}", median(s_same));
        println!("  story: related_versions:    {:.2}", median(s_related));
        println!("  story: quotes_for:          {:.2}", median(s_quotes));
        println!("  story: background_for:      {:.2}", median(s_background));
    }
}

pub(crate) fn cmd_eval(args: &[String]) {
    match args.first().map(String::as_str) {
        Some("compare") => return cmd_eval_compare(&args[1..]),
        Some("recommend") => return cmd_eval_recommend(&args[1..]),
        Some("promote") => return cmd_eval_route(&args[1..], true),
        Some("rollback") => return cmd_eval_route(&args[1..], false),
        _ => {}
    }
    if args.first().map(String::as_str) != Some("run") {
        eprintln!(
            "usage: rainbow eval run --suite PATH --candidates PATH --out DIR | rainbow eval compare --baseline DIR --candidate DIR --out DIR"
        );
        std::process::exit(2);
    }
    let mut suite_path = String::new();
    let mut cand_path = String::new();
    let mut out_dir = String::new();
    let mut it = args.iter().skip(1);
    while let Some(flag) = it.next() {
        let Some(v) = it.next() else {
            eprintln!("missing value for {flag}");
            std::process::exit(2);
        };
        match flag.as_str() {
            "--suite" => suite_path.clone_from(v),
            "--candidates" => cand_path.clone_from(v),
            "--out" => out_dir.clone_from(v),
            _ => {
                eprintln!("unknown flag {flag}");
                std::process::exit(2);
            }
        }
    }
    let suite: Value = serde_json::from_str(
        &std::fs::read_to_string(&suite_path).unwrap_or_else(|e| err_exit(&format!("suite: {e}"))),
    )
    .unwrap_or_else(|e| err_exit(&format!("suite parse: {e}")));
    let candidates: Value = serde_json::from_str(
        &std::fs::read_to_string(&cand_path)
            .unwrap_or_else(|e| err_exit(&format!("candidates: {e}"))),
    )
    .unwrap_or_else(|e| err_exit(&format!("candidates parse: {e}")));
    if let Err(e) = validate_suite(&suite) {
        eprintln!("eval refused: {e}");
        std::process::exit(2);
    }
    let start = std::time::Instant::now();
    let report = build_report(&suite, &candidates);
    let elapsed_ms = start.elapsed().as_millis();
    std::fs::create_dir_all(&out_dir).unwrap_or_else(|e| err_exit(&format!("out dir: {e}")));
    std::fs::write(
        Path::new(&out_dir).join("report.json"),
        serde_json::to_string_pretty(&report).unwrap_or_default(),
    )
    .unwrap_or_else(|e| err_exit(&format!("write report: {e}")));
    // Timing stays out of report.json so replay diffs are deterministic.
    std::fs::write(
        Path::new(&out_dir).join("timing.json"),
        json!({"elapsed_ms": elapsed_ms}).to_string(),
    )
    .unwrap_or_else(|e| err_exit(&format!("write timing: {e}")));
    println!("eval report written to {out_dir}/report.json");
}

pub(crate) fn cmd_eval_compare(args: &[String]) {
    let mut baseline_dir = String::new();
    let mut candidate_dir = String::new();
    let mut out_dir = String::new();
    let mut it = args.iter();
    while let Some(flag) = it.next() {
        let Some(v) = it.next() else {
            eprintln!("missing value for {flag}");
            std::process::exit(2);
        };
        match flag.as_str() {
            "--baseline" => baseline_dir.clone_from(v),
            "--candidate" => candidate_dir.clone_from(v),
            "--out" => out_dir.clone_from(v),
            _ => {
                eprintln!("unknown flag {flag}");
                std::process::exit(2);
            }
        }
    }
    let load = |dir: &str, label: &str| -> Value {
        serde_json::from_str(
            &std::fs::read_to_string(Path::new(dir).join("report.json"))
                .unwrap_or_else(|e| err_exit(&format!("{label} report: {e}"))),
        )
        .unwrap_or_else(|e| err_exit(&format!("{label} report parse: {e}")))
    };
    let comparison = compare_reports(
        &load(&baseline_dir, "baseline"),
        &load(&candidate_dir, "candidate"),
    );
    std::fs::create_dir_all(&out_dir).unwrap_or_else(|e| err_exit(&format!("out dir: {e}")));
    std::fs::write(
        Path::new(&out_dir).join("comparison.json"),
        serde_json::to_string_pretty(&comparison).unwrap_or_default(),
    )
    .unwrap_or_else(|e| err_exit(&format!("write comparison: {e}")));
    let mut md = String::from("# Eval comparison\n\n");
    if let Some(verdicts) = comparison.get("verdicts").and_then(Value::as_array) {
        for v in verdicts {
            {
                use std::fmt::Write as _;
                let _ = writeln!(
                    md,
                    "- {}: {} (paired {}, heldout {}, baseline {}/candidate {})",
                    v.get("role").and_then(Value::as_str).unwrap_or(""),
                    v.get("verdict").and_then(Value::as_str).unwrap_or(""),
                    v.get("paired").and_then(Value::as_u64).unwrap_or(0),
                    v.get("heldout").and_then(Value::as_u64).unwrap_or(0),
                    v.get("baseline_all_ok")
                        .and_then(Value::as_u64)
                        .unwrap_or(0),
                    v.get("candidate_all_ok")
                        .and_then(Value::as_u64)
                        .unwrap_or(0),
                );
            }
        }
    }
    std::fs::write(Path::new(&out_dir).join("comparison.md"), md)
        .unwrap_or_else(|e| err_exit(&format!("write comparison.md: {e}")));
    println!("comparison written to {out_dir}/comparison.json");
}

pub(crate) fn cmd_eval_recommend(args: &[String]) {
    let (Some(cmp_path), Some(out_path)) =
        (flag_val(args, "--comparison"), flag_val(args, "--out"))
    else {
        eprintln!("usage: rainbow eval recommend --comparison FILE --out FILE");
        std::process::exit(2);
    };
    let cmp: Value = serde_json::from_str(
        &std::fs::read_to_string(&cmp_path)
            .unwrap_or_else(|e| err_exit(&format!("comparison: {e}"))),
    )
    .unwrap_or_else(|e| err_exit(&format!("comparison parse: {e}")));
    std::fs::write(
        &out_path,
        serde_json::to_string_pretty(&recommend_route(&cmp)).unwrap_or_default(),
    )
    .unwrap_or_else(|e| err_exit(&format!("write route: {e}")));
    println!("route proposal written to {out_path}");
}

/// M04 promote/rollback: apply a route file atomically, keeping
/// the previous routes as last-known-good. Refuses non-local
/// providers and unknown model names.
pub(crate) fn cmd_eval_route(args: &[String], promote: bool) {
    let dir = data_dir();
    let _ = std::fs::create_dir_all(&dir);
    let live = dir.join("routes.json");
    let good = dir.join("routes.json.last-known-good");
    if !promote {
        if !good.exists() {
            eprintln!("no last-known-good route to restore");
            std::process::exit(2);
        }
        let bytes = std::fs::read_to_string(&good)
            .unwrap_or_else(|e| err_exit(&format!("read last-known-good: {e}")));
        std::fs::copy(&live, dir.join("routes.json.pre-rollback")).ok();
        atomic_write(&live, &bytes);
        println!("rolled back routes.json to last-known-good");
        return;
    }
    let Some(path) = flag_val(args, "--route") else {
        eprintln!("usage: rainbow eval promote --route FILE");
        std::process::exit(2);
    };
    let route: Value = serde_json::from_str(
        &std::fs::read_to_string(&path).unwrap_or_else(|e| err_exit(&format!("route: {e}"))),
    )
    .unwrap_or_else(|e| err_exit(&format!("route parse: {e}")));
    if route.get("status").and_then(Value::as_str) != Some("proposed") {
        eprintln!("promote refused: route status is not proposed");
        std::process::exit(2);
    }
    for r in route
        .get("routes")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
    {
        if r.get("provider").and_then(Value::as_str) != Some("local") {
            eprintln!("promote refused: non-local provider");
            std::process::exit(2);
        }
        if r.get("model")
            .and_then(Value::as_str)
            .is_none_or(str::is_empty)
        {
            eprintln!("promote refused: route without model");
            std::process::exit(2);
        }
        for pin in [
            "suite",
            "prompt_version",
            "schema_version",
            "scorer_version",
        ] {
            if r.get(pin).and_then(Value::as_str).is_none_or(str::is_empty) {
                eprintln!("promote refused: route not version-pinned ({pin})");
                std::process::exit(2);
            }
        }
    }
    if live.exists() {
        std::fs::copy(&live, &good)
            .unwrap_or_else(|e| err_exit(&format!("preserve last-known-good: {e}")));
    }
    atomic_write(
        &live,
        &serde_json::to_string_pretty(&route).unwrap_or_default(),
    );
    println!("promoted routes to {}", live.display());
}

pub(crate) fn cmd_experiment(args: &[String]) {
    let conn = open_db();
    match args.first().map(String::as_str) {
        Some("start") => {
            let (Some(topic), Some(delta_s)) = (args.get(1), args.get(2)) else {
                eprintln!("usage: rainbow experiment start <topic> <delta -2..2>");
                std::process::exit(2);
            };
            let Ok(delta) = delta_s.parse::<i64>() else {
                eprintln!("delta must be an integer");
                std::process::exit(2);
            };
            match start_experiment(&conn, topic, delta, now()) {
                Ok(id) => println!(
                    "experiment {id} live: boost {topic} by {delta} (two weeks; kept only on a clear win)"
                ),
                Err(e) => err_exit(&e),
            }
        }
        Some("status") => {
            if let Ok(mut st) =
                conn.prepare("SELECT id,topic,delta,state,started FROM experiments ORDER BY id")
                && let Ok(rows) = st.query_map([], |r| {
                    Ok(format!(
                        "#{} {} delta={} state={} started={}",
                        r.get::<_, i64>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, i64>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, i64>(4)?
                    ))
                })
            {
                for row in rows.flatten() {
                    println!("{row}");
                }
            }
        }
        Some("evaluate" | "finalize" | "undo") => {
            let Some(id_s) = args.get(1) else {
                eprintln!("usage: rainbow experiment evaluate|finalize|undo <id>");
                std::process::exit(2);
            };
            let Ok(id) = id_s.parse::<i64>() else {
                eprintln!("id must be an integer");
                std::process::exit(2);
            };
            let result = match args[0].as_str() {
                "evaluate" => {
                    evaluate_experiment(&conn, id, now()).map(|v| format!("experiment {id}: {v:?}"))
                }
                "finalize" => finalize_experiment(&conn, id, now()),
                _ => undo_experiment(&conn, id, now()),
            };
            match result {
                Ok(msg) => println!("{msg}"),
                Err(e) => err_exit(&e),
            }
        }
        _ => {
            eprintln!("usage: rainbow experiment start|status|evaluate|finalize|undo [args]");
            std::process::exit(2);
        }
    }
}

pub(crate) fn cmd_init() {
    let conn = open_db();
    seed(&conn);
    if !data_dir().join("config.toml").exists() {
        let _ = std::fs::write(data_dir().join("config.toml"), DEFAULT_CONFIG_TEMPLATE);
    }
    println!(
        "Initialized {} (idempotent). Seeded fixture corpus if empty.",
        data_dir().display()
    );
}

pub(crate) fn cmd_ask(args: &[String]) {
    let conn = open_db();
    let ans = ask(&conn, &args.join(" "));
    println!("{}", serde_json::to_string_pretty(&ans).unwrap_or_default());
}

pub(crate) fn cmd_add_source(args: &[String]) {
    if args.len() < 2 {
        err_exit("usage: rainbow add-source <name> <url> [topic]");
    }
    let conn = open_db();
    match add_source_row(
        &conn,
        &args[0],
        &args[1],
        args.get(2).map_or("world", String::as_str),
    ) {
        Ok(true) => println!("Added source {}", args[0]),
        Ok(false) => println!("Source already exists: {}", args[0]),
        Err(e) => err_exit(&format!("add-source refused: {e}")),
    }
}

pub(crate) fn cmd_sources(args: &[String]) {
    let conn = open_db();
    match args.first().map(String::as_str) {
        Some("install") => {
            let xml = args
                .get(1)
                .and_then(|p| std::fs::read_to_string(p).ok())
                .unwrap_or_else(|| STARTER_OPML.to_string());
            let res = install_opml(&conn, &xml);
            println!(
                "Installed {} new source(s) from starter pack.",
                res.inserted
            );
            report_import_rejects(&res);
            describe_pack(&xml);
        }
        Some("list") => {
            if let Ok(mut st) =
                conn.prepare("SELECT name,url,topic,enabled FROM sources ORDER BY name")
                && let Ok(rows) = st.query_map([], |r| {
                    Ok((
                        r.get::<usize, String>(0)?,
                        r.get::<usize, String>(1)?,
                        r.get::<usize, String>(2)?,
                        r.get::<usize, i64>(3)?,
                    ))
                })
            {
                for r in rows.flatten() {
                    println!("{} | {} | {} | enabled={}", r.0, r.1, r.2, r.3);
                }
            }
        }
        Some("export") => {
            println!("{}", opml_export(&conn));
        }
        Some("import") => {
            let Some(path) = args.get(1) else {
                err_exit("usage: rainbow sources import <opml-file>")
            };
            let xml = std::fs::read_to_string(path)
                .unwrap_or_else(|e| err_exit(&format!("read {path}: {e}")));
            let res = install_opml(&conn, &xml);
            println!("Imported {} new source(s) from {path}.", res.inserted);
            report_import_rejects(&res);
            describe_pack(&xml);
        }
        _ => err_exit("usage: rainbow sources install|list|export|import <file>"),
    }
}

pub(crate) fn cmd_scout(args: &[String]) {
    let conn = open_db();
    match args.first().map(String::as_str) {
        Some("sweep") => {
            for (id, name, topic, stage, new_topic, stories) in scout_sweep(&conn) {
                println!(
                    "#{id} {name} stage={stage} topic={topic} coverage={} stories={stories}",
                    if new_topic { "+new" } else { "dup" }
                );
            }
        }
        Some("add") => {
            let (Some(name), Some(url)) = (args.get(1), args.get(2)) else {
                eprintln!("usage: rainbow scout add <name> <url> [topic] [provenance]");
                std::process::exit(2);
            };
            let topic = args.get(3).map_or("world", String::as_str);
            let provenance = args.get(4).map_or("", String::as_str);
            // Found stage must pass the access rules: no private
            // hosts, no non-http(s), no login-bearing URLs.
            if let Err(e) = check_url(url) {
                eprintln!("scout add refused: {e}");
                std::process::exit(2);
            }
            match conn.execute(
                "INSERT OR IGNORE INTO candidates(name,url,topic,provenance,created,updated) VALUES(?1,?2,?3,?4,?5,?5)",
                params![name, url, topic, provenance, now()],
            ) {
                Ok(_) => println!("candidate recorded: {name}"),
                Err(e) => err_exit(&format!("scout add: {e}")),
            }
        }
        Some("promote" | "rest") => {
            let (Some(id_s), Some(to)) = (args.get(1), args.get(2)) else {
                eprintln!("usage: rainbow scout promote|rest <id> <watched|trial|kept|resting>");
                std::process::exit(2);
            };
            let Ok(id) = id_s.parse::<i64>() else {
                eprintln!("id must be an integer");
                std::process::exit(2);
            };
            match scout_transition(&conn, id, to) {
                Ok(msg) => println!("candidate {id}: {msg}"),
                Err(e) => {
                    eprintln!("{e}");
                    std::process::exit(2);
                }
            }
        }
        _ => {
            if let Ok(mut stmt) =
                conn.prepare("SELECT id,name,url,stage,provenance FROM candidates ORDER BY id")
                && let Ok(rows) = stmt.query_map([], |r| {
                    Ok(format!(
                        "#{} {} {} stage={} via={}",
                        r.get::<_, i64>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, String>(4)?
                    ))
                })
            {
                for row in rows.flatten() {
                    println!("{row}");
                }
            }
        }
    }
}

pub(crate) fn cmd_prefer(args: &[String]) {
    let (Some(topic), Some(w)) = (args.first(), args.get(1)) else {
        eprintln!("usage: rainbow prefer <topic> <weight -5..5>");
        std::process::exit(2);
    };
    let Ok(w) = w.parse::<i64>() else {
        eprintln!("weight must be an integer");
        std::process::exit(2);
    };
    let conn = open_db();
    set_preference(&conn, topic, w);
    println!("preference set: {topic} = {}", w.clamp(-5, 5));
}

pub(crate) fn cmd_worth_it() {
    let conn = open_db();
    match weekly_worth_it(&conn, now()) {
        Some(id) => println!(
            "was this worth your time? story {id} (answer: POST /api/feedback kind worth-it|not-worth-it)"
        ),
        None => println!("no weekly worth-it prompt due"),
    }
}

pub(crate) fn cmd_diary(args: &[String]) {
    let conn = open_db();
    if args.first().map(String::as_str) == Some("undo") {
        let Ok(id) = args.get(1).map_or("", String::as_str).parse::<i64>() else {
            eprintln!("usage: rainbow diary undo <id>");
            std::process::exit(2);
        };
        println!(
            "{}",
            if undo_diary(&conn, id) {
                "undone"
            } else {
                "nothing to undo"
            }
        );
        return;
    }
    if let Ok(mut stmt) =
        conn.prepare("SELECT id,version,kind,topic,text,undone FROM diary ORDER BY id DESC")
        && let Ok(rows) = stmt.query_map([], |r| {
            Ok(format!(
                "#{} v{} {} {} {} {}",
                r.get::<_, i64>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
                if r.get::<_, i64>(5)? != 0 {
                    "(undone)"
                } else {
                    ""
                }
            ))
        })
    {
        for row in rows.flatten() {
            println!("{row}");
        }
    }
}

pub(crate) fn cmd_learning(args: &[String]) {
    if args.first().map(String::as_str) != Some("reset") {
        eprintln!(
            "usage: rainbow learning reset  # clears learned state, keeps explicit preferences"
        );
        std::process::exit(2);
    }
    let conn = open_db();
    reset_learned_state(&conn);
    println!("learned state reset (explicit preferences kept)");
}

pub(crate) fn cmd_enqueue(args: &[String]) {
    let Some(kind) = args.first() else {
        err_exit("usage: rainbow enqueue <kind> [payload]");
    };
    let conn = open_db();
    let id = enqueue_job(&conn, kind, args.get(1).map_or("", String::as_str));
    println!("queued job {id} ({kind})");
}

pub(crate) fn cmd_worker(args: &[String]) {
    // `rainbow worker once [owner]`: claim one job and commit it as
    // the owner. `rainbow worker run [owner] [rounds]`: loop until
    // the queue drains or rounds run out, retrying failures.
    let mode = args.first().map_or("once", String::as_str);
    let owner = args.get(1).cloned().unwrap_or_else(|| "worker".to_string());
    match mode {
        "once" => {
            let conn = open_db();
            match run_one_job(&conn, &owner, now()) {
                Some(id) => println!("job {id} processed"),
                None => println!("no jobs"),
            }
        }
        "run" => {
            let rounds: usize = args
                .get(2)
                .and_then(|s| s.parse().ok())
                .filter(|n| *n > 0)
                .unwrap_or(10);
            for _ in 0..rounds {
                let conn = open_db();
                if run_one_job(&conn, &owner, now()).is_none() {
                    println!("no jobs");
                    break;
                }
                std::thread::sleep(std::time::Duration::from_secs(1));
            }
        }
        other => err_exit(&format!("unknown worker mode: {other} (use once|run)")),
    }
}

pub(crate) fn cmd_ranking(args: &[String]) {
    if args.first().is_none_or(|a| a != "compare") {
        err_exit("usage: rainbow ranking compare");
    }
    let conn = open_db();
    let control: Vec<i64> = load_stories_control(&conn)
        .iter()
        .take(10)
        .map(|s| s.id)
        .collect();
    let learned: Vec<i64> = load_stories_learned_lite(&conn)
        .iter()
        .take(10)
        .map(|s| s.id)
        .collect();
    println!("control (top 10): {control:?}");
    println!("learned (top 10): {learned:?}");
    println!(
        "same top 10: {}",
        control.iter().zip(&learned).all(|(a, b)| a == b)
    );
}

pub(crate) fn cmd_reindex(args: &[String]) {
    let model = args.first().map_or(EMBEDDING_MODEL, String::as_str);
    let conn = open_db();
    match reindex(&conn, model) {
        Ok(n) => println!("Reindexed {n} stories with {model}"),
        Err(e) => err_exit(&format!("reindex failed: {e}")),
    }
}

/// `rainbow fetch-article <story_id>`: fetch and store one story's full
/// article text through the same guarded path ingest uses (SSRF check,
/// size cap, no sessions, no bypassing refusals). Lets thin feed
/// descriptions be filled on demand instead of waiting for a fresh ingest.
pub(crate) fn cmd_fetch_article(args: &[String]) {
    let Some(id_str) = args.first() else {
        err_exit("usage: rainbow fetch-article <story_id>");
    };
    let Ok(id) = id_str.parse::<i64>() else {
        err_exit("story id must be a number");
    };
    let conn = open_db();
    let Some(story) = get_story(&conn, id) else {
        err_exit(&format!("no story {id}"));
    };
    if has_full_article(&conn, id) {
        println!("story {id} already has a full article");
        return;
    }
    if maybe_fetch_article(&conn, id, &story.url) {
        let len: i64 = conn
            .query_row(
                "SELECT length(body) FROM article_texts WHERE story_id=?1",
                [id],
                |r| r.get(0),
            )
            .unwrap_or(0);
        println!("story {id}: stored {len} chars of article text");
    } else {
        let err: String = conn
            .query_row(
                "SELECT COALESCE(error,'') FROM article_texts WHERE story_id=?1",
                [id],
                |r| r.get(0),
            )
            .unwrap_or_default();
        err_exit(&format!("story {id}: fetch failed: {err}"));
    }
}
