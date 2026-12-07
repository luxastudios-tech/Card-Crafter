//! Project creation, opening, persistence, duplication, validation.

use cardforge_core::project::{self, OpenOptions, Project, DATABASE_FILE, MANIFEST_FILE};
use cardforge_core::CoreError;
use std::fs;

fn opts() -> OpenOptions {
    OpenOptions {
        backup_on_open: false,
        keep_backups: 10,
    }
}

#[test]
fn create_makes_standard_layout() {
    let d = tempfile::tempdir().unwrap();
    let p = Project::create(d.path(), "Example Game", "A test").unwrap();
    assert_eq!(p.root().file_name().unwrap(), "Example Game");
    for dir in project::standard_dirs() {
        assert!(p.root().join(&dir).is_dir(), "{dir} missing");
    }
    assert!(p.root().join(MANIFEST_FILE).is_file());
    assert!(p.root().join(DATABASE_FILE).is_file());
    assert!(uuid::Uuid::parse_str(p.id()).is_ok());
    assert_eq!(
        p.db().get_meta("project_id").unwrap().as_deref(),
        Some(p.id())
    );
}

#[test]
fn same_name_twice_gets_separate_folders_and_ids() {
    let d = tempfile::tempdir().unwrap();
    let a = Project::create(d.path(), "Dupe", "").unwrap();
    let b = Project::create(d.path(), "Dupe", "").unwrap();
    assert_ne!(a.root(), b.root());
    assert_ne!(a.id(), b.id());
    assert_eq!(b.root().file_name().unwrap(), "Dupe-2");
}

#[test]
fn empty_name_is_rejected_without_leaving_folders() {
    let d = tempfile::tempdir().unwrap();
    assert!(matches!(
        Project::create(d.path(), "   ", ""),
        Err(CoreError::Validation(_))
    ));
    assert_eq!(fs::read_dir(d.path()).unwrap().count(), 0);
}

#[test]
fn data_persists_after_reopen() {
    let d = tempfile::tempdir().unwrap();
    let (root, id) = {
        let mut p = Project::create(d.path(), "Persist", "before").unwrap();
        p.update_details(Some("Persisted"), Some("after")).unwrap();
        p.db().set_meta("custom", "value").unwrap();
        (p.root().to_path_buf(), p.id().to_string())
    }; // dropped = closed
    let p = Project::open(&root, opts()).unwrap();
    assert_eq!(p.id(), id);
    assert_eq!(p.manifest().name, "Persisted");
    assert_eq!(p.manifest().description, "after");
    assert_eq!(p.db().get_meta("custom").unwrap().as_deref(), Some("value"));
}

#[test]
fn second_open_is_refused_while_locked() {
    let d = tempfile::tempdir().unwrap();
    let p = Project::create(d.path(), "Locked", "").unwrap();
    let err = Project::open(p.root(), opts()).unwrap_err();
    assert!(matches!(err, CoreError::Locked(_)), "{err:?}");
    let root = p.root().to_path_buf();
    drop(p);
    Project::open(&root, opts()).expect("lock released on close");
}

#[test]
fn projects_are_isolated() {
    let d = tempfile::tempdir().unwrap();
    let a = Project::create(d.path(), "A", "").unwrap();
    let b = Project::create(d.path(), "B", "").unwrap();
    a.db().set_meta("only_in_a", "1").unwrap();
    assert_eq!(b.db().get_meta("only_in_a").unwrap(), None);
    assert_ne!(a.db().path(), b.db().path());
}

#[test]
fn duplicate_copies_data_with_new_identity() {
    let d = tempfile::tempdir().unwrap();
    let src = Project::create(d.path(), "Original", "desc").unwrap();
    src.db().set_meta("payload", "kept").unwrap(); // still in WAL, source open
    fs::write(src.root().join("templates/t.json"), b"{}").unwrap();
    let copy = project::duplicate(src.root(), d.path(), "Copy").unwrap();
    assert_ne!(copy.id, src.id());
    assert_eq!(copy.name, "Copy");
    let c = Project::open(&copy.path, opts()).unwrap();
    assert_eq!(c.db().get_meta("payload").unwrap().as_deref(), Some("kept"));
    assert_eq!(
        c.db().get_meta("project_id").unwrap().as_deref(),
        Some(c.id())
    );
    assert_eq!(
        c.db().get_meta("duplicated_from").unwrap().as_deref(),
        Some(src.id())
    );
    assert!(c.root().join("templates/t.json").exists());
    assert_eq!(c.manifest().description, "desc");
}

#[test]
fn missing_folder_is_not_a_project() {
    let d = tempfile::tempdir().unwrap();
    fs::create_dir(d.path().join("empty")).unwrap();
    let err = Project::open(&d.path().join("empty"), opts()).unwrap_err();
    assert!(matches!(err, CoreError::NotFound(_)), "{err:?}");
}

#[test]
fn corrupt_manifest_falls_back_to_backup() {
    let d = tempfile::tempdir().unwrap();
    let root = {
        let mut p = Project::create(d.path(), "Bak", "").unwrap();
        p.save().unwrap(); // second save creates project.json.bak
        p.root().to_path_buf()
    };
    fs::write(root.join(MANIFEST_FILE), b"{ broken").unwrap();
    let p = Project::open(&root, opts()).unwrap();
    assert!(p.open_report.manifest_restored_from_backup);
    assert_eq!(p.manifest().name, "Bak");
    // The repaired manifest was written back.
    let reread: serde_json::Value =
        serde_json::from_slice(&fs::read(root.join(MANIFEST_FILE)).unwrap()).unwrap();
    assert_eq!(reread["name"], "Bak");
}

#[test]
fn corrupt_manifest_without_backup_is_an_error() {
    let d = tempfile::tempdir().unwrap();
    let root = Project::create(d.path(), "Bad", "")
        .unwrap()
        .root()
        .to_path_buf();
    fs::write(root.join(MANIFEST_FILE), b"not json at all").unwrap();
    assert!(Project::open(&root, opts()).is_err());
    let report = project::validate(&root);
    assert!(!report.ok);
}

#[test]
fn manifest_with_invalid_id_is_rejected() {
    let d = tempfile::tempdir().unwrap();
    let root = Project::create(d.path(), "BadId", "")
        .unwrap()
        .root()
        .to_path_buf();
    let mut v: serde_json::Value =
        serde_json::from_slice(&fs::read(root.join(MANIFEST_FILE)).unwrap()).unwrap();
    v["id"] = "not-a-uuid".into();
    fs::write(root.join(MANIFEST_FILE), serde_json::to_vec(&v).unwrap()).unwrap();
    let err = Project::open(&root, opts()).unwrap_err();
    assert!(err.to_string().contains("not a valid UUID"), "{err}");
}

#[test]
fn mismatched_database_is_rejected() {
    let d = tempfile::tempdir().unwrap();
    let a = Project::create(d.path(), "A", "")
        .unwrap()
        .root()
        .to_path_buf();
    let b = Project::create(d.path(), "B", "")
        .unwrap()
        .root()
        .to_path_buf();
    fs::copy(b.join(DATABASE_FILE), a.join(DATABASE_FILE)).unwrap();
    for ext in ["-wal", "-shm"] {
        let _ = fs::remove_file(a.join(format!("{DATABASE_FILE}{ext}")));
    }
    let err = Project::open(&a, opts()).unwrap_err();
    assert!(err.to_string().contains("does not match"), "{err}");
}

#[test]
fn missing_database_is_reported() {
    let d = tempfile::tempdir().unwrap();
    let root = Project::create(d.path(), "NoDb", "")
        .unwrap()
        .root()
        .to_path_buf();
    fs::remove_dir_all(root.join("database")).unwrap();
    let err = Project::open(&root, opts()).unwrap_err();
    assert!(err.to_string().contains("database is missing"), "{err}");
}

#[test]
fn newer_project_opens_read_only() {
    let d = tempfile::tempdir().unwrap();
    let root = Project::create(d.path(), "Future", "")
        .unwrap()
        .root()
        .to_path_buf();
    let mut v: serde_json::Value =
        serde_json::from_slice(&fs::read(root.join(MANIFEST_FILE)).unwrap()).unwrap();
    v["compatibility"]["minAppVersion"] = "99.0.0".into();
    v["somethingNew"] = serde_json::json!({ "keep": "me" });
    fs::write(root.join(MANIFEST_FILE), serde_json::to_vec(&v).unwrap()).unwrap();
    let mut p = Project::open(&root, opts()).unwrap();
    assert!(p.is_read_only());
    assert!(p
        .open_report
        .read_only_reason
        .as_deref()
        .unwrap()
        .contains("newer"));
    assert!(p.save().is_err(), "read-only projects cannot be saved");
    assert_eq!(p.manifest().extra["somethingNew"]["keep"], "me");
}

#[test]
fn unknown_manifest_fields_survive_a_save() {
    let d = tempfile::tempdir().unwrap();
    let root = Project::create(d.path(), "Extra", "")
        .unwrap()
        .root()
        .to_path_buf();
    let mut v: serde_json::Value =
        serde_json::from_slice(&fs::read(root.join(MANIFEST_FILE)).unwrap()).unwrap();
    v["addedByNewerVersion"] = 123.into();
    fs::write(root.join(MANIFEST_FILE), serde_json::to_vec(&v).unwrap()).unwrap();
    let mut p = Project::open(&root, opts()).unwrap();
    p.save().unwrap();
    let after: serde_json::Value =
        serde_json::from_slice(&fs::read(root.join(MANIFEST_FILE)).unwrap()).unwrap();
    assert_eq!(after["addedByNewerVersion"], 123);
}

#[test]
fn missing_subfolders_are_recreated_on_open() {
    let d = tempfile::tempdir().unwrap();
    let root = Project::create(d.path(), "Dirs", "")
        .unwrap()
        .root()
        .to_path_buf();
    fs::remove_dir_all(root.join("assets/icons")).unwrap();
    let report = project::validate(&root);
    assert!(report.ok, "missing folders are warnings, not errors");
    assert!(!report.findings.is_empty());
    let p = Project::open(&root, opts()).unwrap();
    assert!(p
        .open_report
        .recreated_dirs
        .contains(&"assets/icons".to_string()));
}

#[test]
fn list_finds_projects_and_reports_broken_ones() {
    let d = tempfile::tempdir().unwrap();
    Project::create(d.path(), "Good", "").unwrap();
    let bad = d.path().join("Broken");
    fs::create_dir(&bad).unwrap();
    fs::write(bad.join(MANIFEST_FILE), b"{}").unwrap();
    fs::create_dir(d.path().join("NotAProject")).unwrap();
    let list = project::list(d.path()).unwrap();
    assert_eq!(list.len(), 2);
    assert!(list
        .iter()
        .any(|l| l.summary.as_ref().is_some_and(|s| s.name == "Good")));
    assert!(list.iter().any(|l| l.error.is_some()));
}

#[test]
fn renaming_the_folder_keeps_identity() {
    let d = tempfile::tempdir().unwrap();
    let (root, id) = {
        let p = Project::create(d.path(), "Before", "").unwrap();
        (p.root().to_path_buf(), p.id().to_string())
    };
    let moved = d.path().join("Somewhere Else");
    fs::rename(&root, &moved).unwrap();
    let p = Project::open(&moved, opts()).unwrap();
    assert_eq!(p.id(), id);
}
