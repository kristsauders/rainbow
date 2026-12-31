//! CLI commands (T34 step: moved out of main.rs, one module per area like
//! the G19 test split). These are the operator-facing subcommands; the
//! dispatch lives in `main`.
use super::{
    BACKUP_CHUNK_PAGES, BACKUP_CHUNK_PAUSE, Connection, PathBuf, backup_asset_paths,
    backup_assets_dir, data_dir, db_path, err_exit, open_db, run_drill, run_drill_archive,
    safe_asset_rel, sanitized_export, verify_backup_assets, verify_db,
};

pub(crate) fn cmd_backup(args: &[String]) {
    let dest = args.first().cloned().unwrap_or_else(|| {
        data_dir()
            .join("backup.sqlite3")
            .to_string_lossy()
            .into_owned()
    });
    // Write to a temp file and only publish it once verified, so a partial
    // or corrupt backup is never advertised as good.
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
    if let Err(e) = std::fs::rename(&tmp, &dest) {
        let _ = std::fs::remove_dir_all(&side);
        err_exit(&format!("backup publish: {e}"));
    }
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
            Ok(()) => std::fs::rename(&tmp, &keep)
                .unwrap_or_else(|e| err_exit(&format!("pre-restore publish: {e}"))),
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
