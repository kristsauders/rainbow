//! G22: backup hygiene tests. Stray database copies are found, aged and
//! consolidated (moved, never deleted) in a temp home.
use super::*;

fn write_file(path: &Path, contents: &str) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(path, contents).unwrap();
}

fn temp_home(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "rainbow-g22-{tag}-{}-{}",
        std::process::id(),
        now()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("backups")).unwrap();
    dir
}

#[test]
fn g22_retention_backup_name_accepts_only_timestamped_names() {
    assert!(retention_backup_name("rainbow-20261230-090954.sqlite3"));
    assert!(!retention_backup_name(
        "rainbow-20261230-205157-manual-atomfix.sqlite3"
    ));
    assert!(!retention_backup_name("rainbow-.sqlite3"));
    assert!(!retention_backup_name("rainbow-2026123-090954.sqlite3"));
    assert!(!retention_backup_name("backup.sqlite3"));
    assert!(!retention_backup_name("rainbow-20261230-090954.assets"));
}

#[test]
fn g22_stray_db_copies_lists_only_unmanaged_copies() {
    let home = temp_home("scan");
    write_file(&home.join("rainbow.sqlite3"), "live");
    write_file(&home.join("rainbow.sqlite3-wal"), "wal");
    write_file(&home.join("backup.sqlite3"), "retained");
    write_file(&home.join("rainbow.sqlite3.bak-2026-12-30-x"), "stray one");
    write_file(&home.join("rainbow.sqlite3.pre-migration"), "stray two");
    write_file(&home.join("config.toml.bak-y"), "not a db");
    write_file(
        &home.join("backups/rainbow-20261230-090954.sqlite3"),
        "retained",
    );
    write_file(
        &home.join("backups/rainbow-20261230-205157-manual.sqlite3"),
        "manual",
    );
    write_file(&home.join("backups/notes.txt"), "not a db");

    let copies = stray_db_copies(&home, now());
    let names: Vec<&str> = copies.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(
        names,
        vec![
            "rainbow-20261230-205157-manual.sqlite3",
            "rainbow.sqlite3.bak-2026-12-30-x",
            "rainbow.sqlite3.pre-migration",
        ],
        "sorted, live/retained/wal/non-db excluded"
    );
    assert!(copies.iter().all(|c| c.bytes > 0));
    assert!(copies.iter().all(|c| c.age_days == 0));
    assert!(copies[0].in_backups, "manual name sits in backups/");
    assert!(!copies[1].in_backups && !copies[2].in_backups);
    std::fs::remove_dir_all(&home).unwrap();
}

#[test]
fn g22_stray_age_is_pure_over_mtime_and_now() {
    let home = temp_home("age");
    write_file(&home.join("rainbow.sqlite3.bak-old"), "x");
    let copies = stray_db_copies(&home, now() + 3 * 86_400);
    assert_eq!(copies.len(), 1);
    assert_eq!(copies[0].age_days, 3);
    std::fs::remove_dir_all(&home).unwrap();
}

#[test]
fn g22_consolidate_moves_old_strays_with_sidecars_and_never_deletes() {
    let home = temp_home("consolidate");
    write_file(&home.join("rainbow.sqlite3.bak-old"), "old stray");
    write_file(&home.join("rainbow.sqlite3.assets/figure-1.png"), "sidecar");
    write_file(&home.join("rainbow.sqlite3.bak-young"), "young stray");
    write_file(
        &home.join("backups/rainbow-20261230-205157-manual.sqlite3"),
        "manual in backups",
    );

    // Age gate from a future vantage point: everything reads 5d old, so
    // a 10d threshold moves nothing and a 3d threshold moves the root
    // strays (the manual copy in backups/ is never touched).
    let copies = stray_db_copies(&home, now() + 5 * 86_400);
    let (moved, _) = consolidate_strays(&copies, 10);
    assert_eq!(moved.len(), 0, "younger than the threshold");
    let (moved, _) = consolidate_strays(&copies, 3);
    assert_eq!(
        moved,
        vec![
            "rainbow.sqlite3.bak-old".to_string(),
            "rainbow.sqlite3.bak-young".to_string()
        ]
    );
    // Both now live under backups/, the sidecar travelled with its DB
    // (with_extension("assets"), the backup_assets_dir convention), and
    // nothing was deleted.
    assert!(home.join("backups/rainbow.sqlite3.bak-old").is_file());
    assert!(home.join("backups/rainbow.sqlite3.bak-young").is_file());
    assert!(
        home.join("backups/rainbow.sqlite3.assets/figure-1.png")
            .is_file()
    );
    assert!(!home.join("rainbow.sqlite3.bak-old").exists());
    assert!(
        home.join("backups/rainbow-20261230-205157-manual.sqlite3")
            .is_file()
    );

    // A name collision leaves the copy in place and is reported.
    write_file(&home.join("rainbow.sqlite3.bak-old"), "collision");
    let copies = stray_db_copies(&home, now());
    let (moved, kept) = consolidate_strays(&copies, 0);
    assert_eq!(moved.len(), 0);
    assert_eq!(kept.len(), 1);
    assert!(kept[0].contains("target exists"));
    std::fs::remove_dir_all(&home).unwrap();
}

/// T53/F21: the repair pass tightens the home (dirs 0700, reading-data
/// files 0600) and never touches anything else, never deletes, never
/// loosens.
#[cfg(unix)]
#[test]
fn t53_tighten_private_home_fixes_loose_modes() {
    use std::os::unix::fs::PermissionsExt;
    let home = temp_home("perm");
    write_file(&home.join("rainbow.sqlite3"), "live");
    write_file(&home.join("rainbow.sqlite3-wal"), "wal");
    write_file(&home.join("rainbow.sqlite3.pre-migration"), "safety");
    write_file(&home.join("backup.sqlite3"), "retained");
    write_file(
        &home.join("backups/rainbow-20261231-000000.sqlite3"),
        "scheduled",
    );
    write_file(&home.join("config.toml"), "[ui]\ntheme = \"auto\"\n");
    write_file(&home.join("assets/img.jpg"), "media");
    // Deliberately loosen everything the repair pass should touch.
    let loose = std::fs::Permissions::from_mode(0o666);
    for p in [
        home.join("rainbow.sqlite3"),
        home.join("rainbow.sqlite3-wal"),
        home.join("rainbow.sqlite3.pre-migration"),
        home.join("backup.sqlite3"),
        home.join("backups/rainbow-20261231-000000.sqlite3"),
    ] {
        std::fs::set_permissions(&p, loose.clone()).unwrap();
    }
    std::fs::set_permissions(&home, std::fs::Permissions::from_mode(0o777)).unwrap();
    std::fs::set_permissions(home.join("backups"), std::fs::Permissions::from_mode(0o777)).unwrap();

    let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
    // Modes to prove untouched: whatever umask gave them, the repair pass
    // must not change config or asset files.
    let config_mode = mode(&home.join("config.toml"));
    let asset_mode = mode(&home.join("assets/img.jpg"));
    let n = tighten_private_home_under(&home);
    assert!(n >= 7, "counted the tightened paths: {n}");
    assert_eq!(mode(&home), 0o700);
    assert_eq!(mode(&home.join("backups")), 0o700);
    for f in [
        "rainbow.sqlite3",
        "rainbow.sqlite3-wal",
        "rainbow.sqlite3.pre-migration",
        "backup.sqlite3",
        "backups/rainbow-20261231-000000.sqlite3",
    ] {
        assert_eq!(mode(&home.join(f)), 0o600, "{f} is private");
    }
    // Never loosens, never deletes: config and asset files keep their modes.
    assert_eq!(mode(&home.join("config.toml")), config_mode);
    assert_eq!(mode(&home.join("assets/img.jpg")), asset_mode);
    assert!(home.join("config.toml").is_file());
    std::fs::remove_dir_all(&home).unwrap();
}
