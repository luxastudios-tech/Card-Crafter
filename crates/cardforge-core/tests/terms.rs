//! The texts people agree to, and the signed record of agreements.

use cardforge_core::agreements::AgreementLog;
use cardforge_core::project::Project;
use cardforge_core::publish::player_terms::{self, PlayerTerms, SampleFor};
use cardforge_core::terms::Terms;
use std::fs;
use std::path::Path;

/// When this fails, one of the texts beside README.md changed. Raise
/// its version in `terms.rs` and in the text, so that everyone is asked
/// again, and only then put the new pair here.
#[test]
fn a_changed_text_needs_a_new_version() {
    for (t, version, hash) in [
        (
            Terms::homebrew(),
            "2",
            "474705b1f146df7aea090afdfc6edd86c6fced1f8afa4180a5d8888364b42f08",
        ),
        (
            Terms::player(),
            "1",
            "c6d929f08c4eecad11db6dc793413468f79783bd28f487ed53c9170473913310",
        ),
        (
            Terms::selling(),
            "1",
            "2571be837f18b4ecce82e58ecca3fc18059e0437552740d615b87f12a6f63541",
        ),
    ] {
        assert_eq!(
            (t.version.as_str(), t.text_sha256().as_str()),
            (version, hash),
            "{}",
            t.title
        );
        assert!(t.text.contains(&format!("\nVersion {version}, ")));
        // The Windows installer reads the file in the computer's own code page.
        assert!(t.text.is_ascii(), "{}", t.title);
    }
}

/// Whoever agrees says plainly that they are an adult, and answers for a
/// minor they agree for.
#[test]
fn only_an_adult_agrees() {
    for t in [Terms::homebrew(), Terms::player()] {
        assert!(t.statements[1].starts_with("I am at least 18 years old. "));
        for part in [
            "you confirm that you are at least 18 years old, and we rely on that",
            "you are responsible for what that person does with",
            "WE ARE NOT LIABLE FOR WHAT A PERSON UNDER 18 DOES",
        ] {
            assert!(t.text.contains(part), "{}: {part}", t.title);
        }
    }
    assert!(Terms::homebrew()
        .text
        .contains("Only a person who is at least 18 years old may sell"));
}

/// The boxes name sections of the text by number.
#[test]
fn the_boxes_point_at_the_right_sections() {
    let headings = |t: &Terms, from: usize, to: usize| -> Vec<String> {
        (from..=to)
            .map(|n| {
                let start = format!("{n}. ");
                let line = t.text.lines().find(|l| l.starts_with(&start)).unwrap();
                line[start.len()..].to_string()
            })
            .collect()
    };
    let h = Terms::homebrew();
    assert!(h.statements[2].contains("sections 12 to 15"));
    assert_eq!(
        headings(&h, 12, 15),
        [
            "No warranty",
            "Limit of our liability",
            "Claims by other people",
            "Disputes"
        ]
    );
    let p = Terms::player();
    assert!(p.statements[2].contains("sections 6 to 9"));
    assert_eq!(
        headings(&p, 6, 9),
        [
            "No warranty",
            "Limit of our liability",
            "Disputes with a creator or another player",
            "Disputes with us"
        ]
    );
}

fn agree(log: &AgreementLog, t: &Terms) {
    log.agree(t, &t.text_sha256(), "0.1.0").unwrap();
}

/// The files that were put aside.
fn aside(dir: &Path) -> usize {
    fs::read_dir(dir.join("agreements"))
        .unwrap()
        .filter(|f| {
            let name = f.as_ref().unwrap().file_name();
            name.to_string_lossy().contains(".changed-")
        })
        .count()
}

#[test]
fn an_agreement_is_kept_once_with_its_text_and_boxes() {
    let d = tempfile::tempdir().unwrap();
    let log = AgreementLog::new(d.path());
    let t = Terms::homebrew();
    assert_eq!(log.current(&t), None);
    assert!(log.require(&t).is_err());
    let first = log.agree(&t, &t.text_sha256(), "0.1.0").unwrap();
    assert_eq!(first.statements, t.statements);
    assert_eq!(log.agree(&t, &t.text_sha256(), "0.2.0").unwrap(), first);
    let kept = d.path().join("agreements/texts");
    let kept = fs::read_to_string(kept.join(format!("{}.txt", t.text_sha256()))).unwrap();
    assert_eq!(kept, t.text);

    let again = AgreementLog::new(d.path());
    again.require(&t).unwrap();
    agree(&again, &Terms::player());
    let list = again.list();
    assert_eq!(list.len(), 2);
    assert_eq!((list[0].number, list[1].number), (1, 2));
    assert!(list[0].previous.is_empty() && !list[1].previous.is_empty());
}

#[test]
fn a_new_version_or_text_asks_again_and_keeps_the_old_agreement() {
    let d = tempfile::tempdir().unwrap();
    let log = AgreementLog::new(d.path());
    let old = Terms {
        version: "1".into(),
        text: "Old".into(),
        ..Terms::homebrew()
    };
    agree(&log, &old);
    assert_eq!(log.current(&Terms::homebrew()), None);
    assert!(
        log.agree(&Terms::homebrew(), &old.text_sha256(), "0.1.0")
            .is_err(),
        "agreeing to a text that was not shown"
    );
    agree(&log, &Terms::homebrew());
    assert!(log.current(&old).is_some());

    // A creator's terms count for every version with the same text, and
    // only for the publisher who wrote them.
    let game = Terms {
        document: "game:me.g".into(),
        version: "1.0.0".into(),
        text: "Be kind.".into(),
        publisher_key: Some("a".into()),
        ..Terms::player()
    };
    agree(&log, &game);
    let next = |version: &str, text: &str, key: &str| Terms {
        version: version.into(),
        text: text.into(),
        publisher_key: Some(key.into()),
        ..game.clone()
    };
    assert!(log.current(&next("1.1.0", "Be kind.", "a")).is_some());
    assert!(log.current(&next("1.1.0", "Be kinder.", "a")).is_none());
    assert!(log.current(&next("1.0.0", "Be kind.", "b")).is_none());
}

type Edit = fn(&mut serde_json::Value);

#[test]
fn any_edit_is_noticed_and_set_aside() {
    let edits: [(&str, Edit); 6] = [
        ("another date", |v| {
            let c = v["entries"][0]["content"].as_str().unwrap();
            let c = c.replace("\"agreedAt\":\"2", "\"agreedAt\":\"1");
            v["entries"][0]["content"] = c.into();
        }),
        ("the last entry removed", |v| {
            v["entries"].as_array_mut().unwrap().pop();
        }),
        ("the first entry removed", |v| {
            v["entries"].as_array_mut().unwrap().remove(0);
        }),
        ("entries swapped", |v| {
            v["entries"].as_array_mut().unwrap().swap(0, 1);
        }),
        ("a signature from another entry", |v| {
            v["entries"][0]["signature"] = v["entries"][1]["signature"].clone();
        }),
        ("something added", |v| v["note"] = "x".into()),
    ];
    for (what, edit) in edits {
        let d = tempfile::tempdir().unwrap();
        let log = AgreementLog::new(d.path());
        agree(&log, &Terms::homebrew());
        agree(&log, &Terms::player());
        assert!(!log.changed());
        let mut v = serde_json::from_slice(&fs::read(log.path()).unwrap()).unwrap();
        edit(&mut v);
        fs::write(log.path(), serde_json::to_vec(&v).unwrap()).unwrap();
        assert!(log.changed(), "{what}");
        assert!(log.list().is_empty(), "{what}");
        assert!(log.require(&Terms::homebrew()).is_err(), "{what}");
        agree(&log, &Terms::homebrew());
        assert!(!log.changed(), "{what}");
        assert_eq!(log.list().len(), 1, "{what}");
        assert_eq!(
            aside(d.path()),
            2,
            "{what}: the record and its key are kept"
        );
    }
}

#[test]
fn a_record_signed_with_another_key_does_not_count() {
    let (a, b) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (mine, other) = (AgreementLog::new(a.path()), AgreementLog::new(b.path()));
    agree(&mine, &Terms::player());
    agree(&other, &Terms::homebrew());
    fs::copy(other.path(), mine.path()).unwrap();
    assert!(mine.changed() && mine.list().is_empty());
}

#[test]
fn the_sample_has_to_be_filled_in() {
    let empty = player_terms::sample(&SampleFor::default());
    let why = player_terms::problem(&PlayerTerms { text: empty }).unwrap();
    assert!(why.contains("[YOUR NAME OR COMPANY]") && why.contains("[YOUR EMAIL ADDRESS]"));
    let text = player_terms::sample(&SampleFor {
        game: "Five Realms".into(),
        name: "Test Studio".into(),
        contact: "hello@example.com".into(),
        law: "Kansas".into(),
    });
    assert!(!text.contains(['{', '}', '[', ']']), "{text}");
    // What section 4 of Homebrew's own terms asks for.
    for part in [
        "agreement between you, the player, and Test Studio",
        "LUXA Studios is not a party to this agreement",
        "hello@example.com",
    ] {
        assert!(text.contains(part), "{part}");
    }
    assert_eq!(player_terms::problem(&PlayerTerms { text }), None);
}

#[test]
fn a_projects_terms_are_checked_and_kept() {
    let d = tempfile::tempdir().unwrap();
    let p = Project::create(d.path(), "Terms Test", "").unwrap();
    assert!(player_terms::problem(&player_terms::load(&p).unwrap()).is_some());
    player_terms::save(&p, " Be kind.\r\nAlways. ").unwrap();
    assert_eq!(player_terms::load(&p).unwrap().text, "Be kind.\nAlways.");
    assert!(player_terms::save(&p, &"x".repeat(player_terms::MAX_TEXT + 1)).is_err());
    assert!(player_terms::save(&p, "a\u{7}b").is_err());
}
