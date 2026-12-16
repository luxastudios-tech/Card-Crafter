//! Asset import, duplicate and overwrite protection, removal, missing-file detection.

use cardforge_core::assets::{self, AssetKind, ConflictPolicy, ImportOptions, ImportOutcome};
use cardforge_core::project::{OpenOptions, Project};
use cardforge_core::CoreError;
use std::fs;
use std::path::{Path, PathBuf};

const PNG_1X1: &[u8] = &[
    0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x15, 0xC4,
    0x89, 0x00, 0x00, 0x00, 0x0D, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9C, 0x63, 0xF8, 0xCF, 0xC0, 0xF0,
    0x1F, 0x00, 0x05, 0x00, 0x01, 0xFF, 0x89, 0x99, 0x3D, 0x1D, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45,
    0x4E, 0x44, 0xAE, 0x42, 0x60, 0x82,
];

fn png_variant(tag: u8) -> Vec<u8> {
    let mut v = PNG_1X1.to_vec();
    v.push(tag); // trailing byte changes the hash but keeps the signature
    v
}

fn write(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    let p = dir.join(name);
    fs::write(&p, bytes).unwrap();
    p
}

fn imported(o: ImportOutcome) -> assets::Asset {
    match o {
        ImportOutcome::Imported { asset } => asset,
        other => panic!("expected Imported, got {other:?}"),
    }
}

#[test]
fn import_copies_file_and_registers_it() {
    let d = tempfile::tempdir().unwrap();
    let src = write(d.path(), "Hero Art.PNG", PNG_1X1);
    let p = Project::create(&d.path().join("projects"), "Assets", "").unwrap();
    let a =
        imported(assets::import(&p, &src, AssetKind::Artwork, ImportOptions::default()).unwrap());
    assert_eq!(a.relative_path, "assets/artwork/Hero Art.png");
    assert_eq!(a.mime, "image/png");
    assert_eq!(a.original_filename, "Hero Art.PNG");
    let (_, path) = assets::resolve(&p, &a.id).unwrap();
    assert_eq!(fs::read(path).unwrap(), PNG_1X1);
    assert!(src.exists(), "the original file is untouched");
}

#[test]
fn reference_survives_project_reopen_and_move() {
    let d = tempfile::tempdir().unwrap();
    let src = write(d.path(), "a.png", PNG_1X1);
    let (root, id) = {
        let p = Project::create(&d.path().join("projects"), "Refs", "").unwrap();
        let a =
            imported(assets::import(&p, &src, AssetKind::Icons, ImportOptions::default()).unwrap());
        (p.root().to_path_buf(), a.id)
    };
    let moved = d.path().join("moved-project");
    fs::rename(&root, &moved).unwrap();
    let p = Project::open(
        &moved,
        OpenOptions {
            backup_on_open: false,
            keep_backups: 1,
        },
    )
    .unwrap();
    let (_, path) = assets::resolve(&p, &id).unwrap();
    // Compare canonical forms: Windows temp dirs can use 8.3 short names.
    let moved = dunce::canonicalize(&moved).unwrap();
    assert!(
        path.starts_with(&moved) && path.exists(),
        "{} not under {}",
        path.display(),
        moved.display()
    );
}

#[test]
fn renamed_executable_is_rejected() {
    let d = tempfile::tempdir().unwrap();
    let src = write(
        d.path(),
        "totally-an-image.png",
        b"MZ\x90\x00\x03\x00\x00\x00",
    );
    let p = Project::create(&d.path().join("projects"), "Types", "").unwrap();
    let err = assets::import(&p, &src, AssetKind::Artwork, ImportOptions::default()).unwrap_err();
    assert!(matches!(err, CoreError::UnsupportedType(_)), "{err:?}");
    assert!(assets::list(&p).unwrap().is_empty());
    assert_eq!(
        fs::read_dir(p.root().join("assets/artwork"))
            .unwrap()
            .count(),
        0
    );
}

#[test]
fn font_cannot_be_imported_as_artwork_and_vice_versa() {
    let d = tempfile::tempdir().unwrap();
    let font = write(d.path(), "f.otf", b"OTTO\x00\x0a\x00\x80");
    let img = write(d.path(), "i.png", PNG_1X1);
    let p = Project::create(&d.path().join("projects"), "Kinds", "").unwrap();
    assert!(assets::import(&p, &font, AssetKind::Artwork, ImportOptions::default()).is_err());
    assert!(assets::import(&p, &img, AssetKind::Fonts, ImportOptions::default()).is_err());
    let a =
        imported(assets::import(&p, &font, AssetKind::Fonts, ImportOptions::default()).unwrap());
    assert_eq!(a.relative_path, "assets/fonts/f.otf");
}

#[test]
fn identical_file_is_detected_as_duplicate() {
    let d = tempfile::tempdir().unwrap();
    let a1 = write(d.path(), "one.png", PNG_1X1);
    let a2 = write(d.path(), "two.png", PNG_1X1);
    let p = Project::create(&d.path().join("projects"), "Dup", "").unwrap();
    let first =
        imported(assets::import(&p, &a1, AssetKind::Artwork, ImportOptions::default()).unwrap());
    match assets::import(&p, &a2, AssetKind::Artwork, ImportOptions::default()).unwrap() {
        ImportOutcome::Duplicate { existing } => assert_eq!(existing.id, first.id),
        other => panic!("{other:?}"),
    }
    assert_eq!(assets::list(&p).unwrap().len(), 1);
    let forced = ImportOptions {
        allow_duplicate: true,
        ..Default::default()
    };
    imported(assets::import(&p, &a2, AssetKind::Artwork, forced).unwrap());
    assert_eq!(assets::list(&p).unwrap().len(), 2);
}

#[test]
fn name_clash_never_overwrites() {
    let d = tempfile::tempdir().unwrap();
    fs::create_dir(d.path().join("x")).unwrap();
    fs::create_dir(d.path().join("y")).unwrap();
    let first = write(&d.path().join("x"), "card.png", &png_variant(1));
    let second = write(&d.path().join("y"), "card.png", &png_variant(2));
    let p = Project::create(&d.path().join("projects"), "Clash", "").unwrap();
    let a =
        imported(assets::import(&p, &first, AssetKind::Artwork, ImportOptions::default()).unwrap());

    let cancel = ImportOptions {
        on_conflict: ConflictPolicy::Cancel,
        ..Default::default()
    };
    let err = assets::import(&p, &second, AssetKind::Artwork, cancel).unwrap_err();
    assert!(matches!(err, CoreError::AlreadyExists(_)));
    let (_, path) = assets::resolve(&p, &a.id).unwrap();
    assert_eq!(
        fs::read(&path).unwrap(),
        png_variant(1),
        "original content untouched"
    );

    let b = imported(
        assets::import(&p, &second, AssetKind::Artwork, ImportOptions::default()).unwrap(),
    );
    assert_eq!(b.relative_path, "assets/artwork/card-2.png");
    assert_eq!(fs::read(&path).unwrap(), png_variant(1));
}

#[test]
fn removal_needs_confirmation_and_moves_to_trash() {
    let d = tempfile::tempdir().unwrap();
    let src = write(d.path(), "r.png", PNG_1X1);
    let p = Project::create(&d.path().join("projects"), "Remove", "").unwrap();
    let a =
        imported(assets::import(&p, &src, AssetKind::Artwork, ImportOptions::default()).unwrap());
    assert!(matches!(
        assets::remove(&p, &a.id, false),
        Err(CoreError::Cancelled(_))
    ));
    assert_eq!(
        assets::list(&p).unwrap().len(),
        1,
        "nothing removed without confirmation"
    );
    let trashed = assets::remove(&p, &a.id, true).unwrap();
    assert!(trashed.exists() && trashed.starts_with(p.root().join("backups/trash")));
    assert!(!p.root().join(&a.relative_path).exists());
    assert!(assets::list(&p).unwrap().is_empty());
    let audits: i64 = p
        .db()
        .conn()
        .query_row(
            "SELECT count(*) FROM audit_log WHERE action='asset.remove'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(audits, 1);
}

#[test]
fn scan_detects_missing_changed_and_untracked_files() {
    let d = tempfile::tempdir().unwrap();
    let p = Project::create(&d.path().join("projects"), "Scan", "").unwrap();
    let gone = imported(
        assets::import(
            &p,
            &write(d.path(), "gone.png", &png_variant(1)),
            AssetKind::Artwork,
            ImportOptions::default(),
        )
        .unwrap(),
    );
    let edited = imported(
        assets::import(
            &p,
            &write(d.path(), "edit.png", &png_variant(2)),
            AssetKind::Artwork,
            ImportOptions::default(),
        )
        .unwrap(),
    );
    let fine = imported(
        assets::import(
            &p,
            &write(d.path(), "fine.png", &png_variant(3)),
            AssetKind::Artwork,
            ImportOptions::default(),
        )
        .unwrap(),
    );
    fs::remove_file(p.root().join(&gone.relative_path)).unwrap();
    let mut changed = png_variant(2);
    changed.extend_from_slice(b"more bytes");
    fs::write(p.root().join(&edited.relative_path), changed).unwrap();
    fs::write(p.root().join("assets/icons/dropped-in.png"), PNG_1X1).unwrap();

    let r = assets::scan(&p, true).unwrap();
    assert_eq!(
        r.missing.iter().map(|a| &a.id).collect::<Vec<_>>(),
        vec![&gone.id]
    );
    assert_eq!(
        r.changed.iter().map(|a| &a.id).collect::<Vec<_>>(),
        vec![&edited.id]
    );
    assert_eq!(r.untracked, vec!["assets/icons/dropped-in.png".to_string()]);
    assert!(!r.missing.iter().chain(&r.changed).any(|a| a.id == fine.id));

    let adopted = assets::adopt(&p, "assets/icons/dropped-in.png").unwrap();
    assert_eq!(adopted.kind, AssetKind::Icons);
    assert!(assets::scan(&p, false).unwrap().untracked.is_empty());
}

#[test]
fn adopt_refuses_paths_outside_assets() {
    let d = tempfile::tempdir().unwrap();
    let p = Project::create(&d.path().join("projects"), "Adopt", "").unwrap();
    assert!(assets::adopt(&p, "../outside.png").is_err());
    assert!(assets::adopt(&p, "database/game.db").is_err());
}

#[test]
fn oversized_file_is_rejected() {
    let d = tempfile::tempdir().unwrap();
    let big = d.path().join("big.png");
    let f = fs::File::create(&big).unwrap();
    f.set_len(assets::MAX_ASSET_BYTES + 1).unwrap();
    let p = Project::create(&d.path().join("projects"), "Big", "").unwrap();
    let err = assets::import(&p, &big, AssetKind::Artwork, ImportOptions::default()).unwrap_err();
    assert!(err.to_string().contains("limit"), "{err}");
}

#[test]
fn setup_snapshot_lists_imported_icons_by_file_name() {
    let dir = tempfile::tempdir().unwrap();
    let p = Project::create(&dir.path().join("projects"), "Icons", "").unwrap();
    let icon = imported(
        assets::import(
            &p,
            &write(dir.path(), "tap.png", &png_variant(1)),
            AssetKind::Icons,
            ImportOptions::default(),
        )
        .unwrap(),
    );
    imported(
        assets::import(
            &p,
            &write(dir.path(), "dragon.png", &png_variant(2)),
            AssetKind::Artwork,
            ImportOptions::default(),
        )
        .unwrap(),
    );
    let snap = cardforge_core::setup::snapshot(p.db()).unwrap();
    assert_eq!(snap.icons.len(), 1, "only icons, not artwork");
    assert_eq!(snap.icons[0].id, icon.id);
    assert_eq!(snap.icons[0].file_name, "tap.png");
}

#[test]
fn sounds_are_their_own_kind_and_rules_refer_to_them() {
    use cardforge_core::setup::{self, sound::SoundEvent};
    let d = tempfile::tempdir().unwrap();
    let wav = write(
        d.path(),
        "Hit.wav",
        b"RIFF\x24\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0",
    );
    let img = write(d.path(), "i.png", PNG_1X1);
    let p = Project::create(&d.path().join("projects"), "Sounds", "").unwrap();
    assert!(p.root().join("assets/sounds").is_dir());
    assert!(assets::import(&p, &wav, AssetKind::Artwork, ImportOptions::default()).is_err());
    assert!(assets::import(&p, &img, AssetKind::Sounds, ImportOptions::default()).is_err());
    let a =
        imported(assets::import(&p, &wav, AssetKind::Sounds, ImportOptions::default()).unwrap());
    assert_eq!(a.relative_path, "assets/sounds/Hit.wav");
    assert_eq!(a.mime, "audio/wav");
    assert_eq!(a.kind, AssetKind::Sounds);

    // The rules name the sound; a missing sound is refused like any asset.
    let mut rules = setup::get_rules(p.db()).unwrap();
    rules.sound.events.insert(
        SoundEvent::Damage,
        setup::sound::SoundCue {
            asset_id: a.id.clone(),
            volume: 60,
        },
    );
    rules.sound.battle_music = Some(setup::sound::SoundCue {
        asset_id: "nope".into(),
        volume: 100,
    });
    assert!(setup::save_rules(&p, &rules).is_err());
    rules.sound.battle_music = None;
    setup::save_rules(&p, &rules).unwrap();
    let back = setup::get_rules(p.db()).unwrap();
    assert_eq!(back.sound.events[&SoundEvent::Damage].volume, 60);
}
