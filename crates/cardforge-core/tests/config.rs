//! Configuration persistence and recovery.

use cardforge_core::config::{
    AppConfig, ConfigNoticeKind, ConfigStore, GuideSettings, GuideStatus, Theme,
};
use std::fs;

fn store() -> (tempfile::TempDir, ConfigStore) {
    let d = tempfile::tempdir().unwrap();
    let s = ConfigStore::new(d.path().join("config"), d.path().join("Documents"));
    (d, s)
}

#[test]
fn missing_config_creates_defaults() {
    let (d, s) = store();
    let (cfg, notices) = s.load();
    assert_eq!(cfg, AppConfig::defaults(&d.path().join("Documents")));
    assert_eq!(notices[0].kind, ConfigNoticeKind::CreatedDefaults);
    assert!(s.path().exists(), "defaults are written to disk");
    assert!(cfg.projects_directory.ends_with("CardForge/Projects"));
}

#[test]
fn settings_persist_across_loads() {
    let (_d, s) = store();
    let (mut cfg, _) = s.load();
    cfg.ui.theme = Theme::Dark;
    cfg.ui.window.width = 1600;
    cfg.backups.keep = 3;
    s.save(&cfg).unwrap();
    let (again, notices) = s.load();
    assert_eq!(again, cfg);
    assert!(notices.is_empty());
}

#[test]
fn homebrew_theme_persists() {
    let (_d, s) = store();
    let (mut cfg, _) = s.load();
    cfg.ui.theme = Theme::Homebrew;
    s.save(&cfg).unwrap();
    let text = fs::read_to_string(s.path()).unwrap();
    assert!(text.contains("\"homebrew\""), "saved as a lowercase name");
    let (again, notices) = s.load();
    assert_eq!(again.ui.theme, Theme::Homebrew);
    assert!(notices.is_empty());
}

#[test]
fn corrupt_file_is_quarantined_and_backup_restored() {
    let (_d, s) = store();
    let (mut cfg, _) = s.load();
    cfg.ui.theme = Theme::Light;
    s.save(&cfg).unwrap();
    fs::write(s.path(), b"{ this is not json").unwrap();
    let (recovered, notices) = s.load();
    assert_eq!(
        recovered.ui.theme,
        Theme::Light,
        "restored from config.backup.json"
    );
    let kinds: Vec<_> = notices.iter().map(|n| n.kind).collect();
    assert!(kinds.contains(&ConfigNoticeKind::InvalidFileQuarantined));
    assert!(kinds.contains(&ConfigNoticeKind::RestoredFromBackup));
    let quarantined = fs::read_dir(s.dir())
        .unwrap()
        .filter_map(Result::ok)
        .any(|e| {
            e.file_name()
                .to_string_lossy()
                .starts_with("config.invalid-")
        });
    assert!(
        quarantined,
        "the bad file is kept for inspection, not deleted"
    );
}

#[test]
fn corrupt_file_without_backup_falls_back_to_defaults() {
    let (d, s) = store();
    fs::create_dir_all(s.dir()).unwrap();
    fs::write(s.path(), b"[1,2,3]").unwrap();
    let (cfg, _) = s.load();
    assert_eq!(cfg, AppConfig::defaults(&d.path().join("Documents")));
}

#[test]
fn invalid_fields_are_reset_individually() {
    let (d, s) = store();
    fs::create_dir_all(s.dir()).unwrap();
    let docs = d.path().join("Documents");
    let json = serde_json::json!({
        "configVersion": 1,
        "projectsDirectory": "D:/Games/MyProjects",
        "customEffectsDirectory": 42,
        "ui": { "theme": "neon" },
        "backups": { "onOpen": false, "keep": 5 },
        "recentProjects": [
            { "id": "a", "path": "D:/a", "name": "A", "openedAt": "2026-12-01T00:00:00Z" },
            { "id": 7 }
        ],
        "futureSetting": true
    });
    fs::write(s.path(), serde_json::to_vec(&json).unwrap()).unwrap();
    let (cfg, notices) = s.load();
    assert_eq!(
        cfg.projects_directory,
        std::path::PathBuf::from("D:/Games/MyProjects"),
        "valid field kept"
    );
    assert_eq!(
        cfg.custom_effects_directory,
        docs.join("CardForge").join("CustomEffects"),
        "invalid field reset"
    );
    assert_eq!(cfg.ui.theme, Theme::System);
    assert!(!cfg.backups.on_open);
    assert_eq!(cfg.backups.keep, 5);
    assert_eq!(
        cfg.recent_projects.len(),
        1,
        "only the broken recent entry is dropped"
    );
    assert!(notices
        .iter()
        .all(|n| n.kind == ConfigNoticeKind::FieldReset));
    assert_eq!(notices.len(), 3);
}

#[test]
fn recent_projects_deduplicate_and_cap() {
    let (_d, s) = store();
    let (mut cfg, _) = s.load();
    for i in 0..20 {
        cfg.touch_recent(
            &format!("id{i}"),
            std::path::Path::new(&format!("/p/{i}")),
            "P",
        );
    }
    cfg.touch_recent("id5", std::path::Path::new("/p/5"), "P");
    assert_eq!(cfg.recent_projects.len(), 15);
    assert_eq!(cfg.recent_projects[0].id, "id5");
    assert_eq!(
        cfg.recent_projects.iter().filter(|r| r.id == "id5").count(),
        1
    );
}

#[test]
fn guide_progress_persists_and_older_files_start_new() {
    let (_d, s) = store();
    let (mut cfg, _) = s.load();
    assert_eq!(cfg.ui.guide.status, GuideStatus::New);
    cfg.ui.guide = GuideSettings {
        status: GuideStatus::Active,
        step: 3,
    };
    s.save(&cfg).unwrap();
    let (again, _) = s.load();
    assert_eq!(again.ui.guide, cfg.ui.guide);

    // A settings file written before the guide existed keeps its theme and
    // gets the guide's default, with nothing reported as reset.
    fs::write(
        s.path(),
        r#"{"configVersion":1,"ui":{"theme":"dark","window":{"width":900,"height":700,"maximized":false}}}"#,
    )
    .unwrap();
    let (old, notices) = s.load();
    assert_eq!(old.ui.theme, Theme::Dark);
    assert_eq!(old.ui.guide.status, GuideStatus::New);
    assert!(notices
        .iter()
        .all(|n| n.kind != ConfigNoticeKind::FieldReset));
}
