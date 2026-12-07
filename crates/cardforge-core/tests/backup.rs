//! Backups, restore, export and import.

use cardforge_core::backup;
use cardforge_core::project::{self, OpenOptions, Project};
use cardforge_core::CoreError;
use std::fs;

fn no_auto() -> OpenOptions {
    OpenOptions {
        backup_on_open: false,
        keep_backups: 10,
    }
}

#[test]
fn opening_creates_backup_and_prunes_old_ones() {
    let d = tempfile::tempdir().unwrap();
    let root = Project::create(d.path(), "Backups", "")
        .unwrap()
        .root()
        .to_path_buf();
    for _ in 0..4 {
        let p = Project::open(
            &root,
            OpenOptions {
                backup_on_open: true,
                keep_backups: 2,
            },
        )
        .unwrap();
        let b = p.open_report.backup.clone().unwrap();
        assert!(b.join("game.db").exists() && b.join("project.json").exists());
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let autos: Vec<_> = backup::list_backups(&root)
        .unwrap()
        .into_iter()
        .filter(|b| b.kind == "auto")
        .collect();
    assert_eq!(autos.len(), 2);
}

#[test]
fn manual_backups_are_never_pruned() {
    let d = tempfile::tempdir().unwrap();
    let p = Project::create(d.path(), "Manual", "").unwrap();
    backup::create_backup(&p, "manual").unwrap();
    backup::prune_backups(p.root(), 1).unwrap();
    assert_eq!(
        backup::list_backups(p.root())
            .unwrap()
            .iter()
            .filter(|b| b.kind == "manual")
            .count(),
        1
    );
}

#[test]
fn restore_requires_confirmation_and_is_reversible() {
    let d = tempfile::tempdir().unwrap();
    let (root, backup_dir) = {
        let p = Project::create(d.path(), "Restore", "").unwrap();
        p.db().set_meta("state", "old").unwrap();
        let b = backup::create_backup(&p, "manual").unwrap();
        p.db().set_meta("state", "new").unwrap();
        (p.root().to_path_buf(), b)
    };
    assert!(matches!(
        backup::restore_backup(&root, &backup_dir, false),
        Err(CoreError::Cancelled(_))
    ));
    let safety = backup::restore_backup(&root, &backup_dir, true).unwrap();
    {
        let p = Project::open(&root, no_auto()).unwrap();
        assert_eq!(p.db().get_meta("state").unwrap().as_deref(), Some("old"));
    }
    // undo the restore using the automatic pre-restore copy
    backup::restore_backup(&root, &safety, true).unwrap();
    let p = Project::open(&root, no_auto()).unwrap();
    assert_eq!(p.db().get_meta("state").unwrap().as_deref(), Some("new"));
}

#[test]
fn restore_refuses_while_project_is_open() {
    let d = tempfile::tempdir().unwrap();
    let p = Project::create(d.path(), "Busy", "").unwrap();
    let b = backup::create_backup(&p, "manual").unwrap();
    assert!(matches!(
        backup::restore_backup(p.root(), &b, true),
        Err(CoreError::Locked(_))
    ));
}

#[test]
fn export_then_import_round_trips() {
    let d = tempfile::tempdir().unwrap();
    let src = Project::create(&d.path().join("a"), "Shared Game", "to share").unwrap();
    src.db().set_meta("payload", "travels").unwrap();
    fs::write(src.root().join("assets/artwork/x.txt"), b"hello").unwrap();
    let file = d.path().join("out/Shared.cfproj");
    backup::export_project(&src, &file).unwrap();
    assert!(file.exists());
    assert!(
        backup::export_project(&src, &file).is_err(),
        "export never overwrites"
    );

    // Import on "another machine" (no id clash): id kept.
    let s = backup::import_project(&file, &d.path().join("b"), &[]).unwrap();
    assert_eq!(s.id, src.id());
    let p = Project::open(&s.path, no_auto()).unwrap();
    assert_eq!(
        p.db().get_meta("payload").unwrap().as_deref(),
        Some("travels")
    );
    assert_eq!(
        fs::read(p.root().join("assets/artwork/x.txt")).unwrap(),
        b"hello"
    );
    assert_eq!(p.manifest().description, "to share");

    // Import where the id already exists: new id assigned.
    let s2 = backup::import_project(&file, &d.path().join("b"), &[src.id().to_string()]).unwrap();
    assert_ne!(s2.id, src.id());
    let p2 = Project::open(&s2.path, no_auto()).unwrap();
    assert_eq!(
        p2.db().get_meta("project_id").unwrap().as_deref(),
        Some(p2.id())
    );
    assert!(project::validate(&s2.path).ok);
}

#[test]
fn import_rejects_path_traversal() {
    use std::io::Write;
    let d = tempfile::tempdir().unwrap();
    let evil = d.path().join("evil.cfproj");
    let mut z = zip::ZipWriter::new(fs::File::create(&evil).unwrap());
    let o = zip::write::SimpleFileOptions::default();
    z.start_file("../../escaped.txt", o).unwrap();
    z.write_all(b"pwned").unwrap();
    z.finish().unwrap();
    let dest = d.path().join("projects");
    assert!(backup::import_project(&evil, &dest, &[]).is_err());
    assert!(!d.path().join("escaped.txt").exists());
    assert!(!dest.parent().unwrap().join("escaped.txt").exists());
    // staging folder cleaned up
    assert_eq!(fs::read_dir(&dest).unwrap().count(), 0);
}

#[test]
fn import_rejects_archive_without_project() {
    use std::io::Write;
    let d = tempfile::tempdir().unwrap();
    let f = d.path().join("empty.cfproj");
    let mut z = zip::ZipWriter::new(fs::File::create(&f).unwrap());
    z.start_file("readme.txt", zip::write::SimpleFileOptions::default())
        .unwrap();
    z.write_all(b"hi").unwrap();
    z.finish().unwrap();
    assert!(backup::import_project(&f, &d.path().join("p"), &[]).is_err());
}
