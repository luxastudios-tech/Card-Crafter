//! The terms of use: which text is in force, and the record of agreements.

use cardforge_core::terms::{self, TermsStore};
use std::fs;

/// When this fails, the text of TERMS.txt changed. Raise `terms::VERSION` and
/// the version line in the text, so that everyone is asked again, and only
/// then put the new pair here.
#[test]
fn a_changed_text_needs_a_new_version() {
    assert_eq!(
        (terms::VERSION, terms::text_hash().as_str()),
        (
            1,
            "b86ec4de29530e5ddbfbd8aab2436c4069756162331007c517432c842b7fe92f"
        )
    );
    assert!(terms::text().contains(&format!("\nVersion {}, ", terms::VERSION)));
}

/// The Windows installer reads the file in the computer's own code page.
#[test]
fn the_text_is_plain_ascii() {
    assert!(terms::text().is_ascii());
}

#[test]
fn an_agreement_is_kept_once() {
    let d = tempfile::tempdir().unwrap();
    let s = TermsStore::new(d.path());
    assert_eq!(s.current(), None);
    let first = s.agree("0.1.0").unwrap();
    assert_eq!(first.version, terms::VERSION);
    assert_eq!(first.text_sha256, terms::text_hash());
    assert_eq!(s.agree("0.2.0").unwrap(), first);
    assert_eq!(TermsStore::new(d.path()).agreements(), vec![first]);
}

#[test]
fn an_older_agreement_does_not_count_but_is_kept() {
    let d = tempfile::tempdir().unwrap();
    let s = TermsStore::new(d.path());
    fs::write(
        s.path(),
        r#"{"agreements":[{"version":0,"textSha256":"x","agreedAt":"2026-01-01T00:00:00Z","appVersion":"0.0.1"}]}"#,
    )
    .unwrap();
    assert_eq!(s.current(), None);
    s.agree("0.1.0").unwrap();
    let versions: Vec<u32> = s.agreements().iter().map(|a| a.version).collect();
    assert_eq!(versions, vec![0, terms::VERSION]);
}

#[test]
fn a_damaged_record_asks_again_and_is_set_aside() {
    let d = tempfile::tempdir().unwrap();
    let s = TermsStore::new(d.path());
    fs::write(s.path(), "{ nope").unwrap();
    assert_eq!(s.current(), None);
    s.agree("0.1.0").unwrap();
    assert!(s.current().is_some());
    assert!(fs::read_dir(d.path()).unwrap().any(|f| f
        .unwrap()
        .file_name()
        .to_string_lossy()
        .starts_with("terms.damaged-")));
}
