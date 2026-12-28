//! Official plugins: signed packages, installing, updating, going back,
//! downloads, and running one as a separate program.
//!
//! The program inside the test plugin is this test itself, copied under
//! another name; that is why it has its own `main` instead of `#[test]`s.
//! Pass a name to run only the tests that contain it.

use cardforge_core::error::CoreResult;
use cardforge_core::plugins::host::Host;
use cardforge_core::plugins::manifest::{Access, RunsIn};
use cardforge_core::plugins::{official_keys, package, platform};
use cardforge_core::publish::key::PublisherKey;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::io::{BufRead, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const ID: &str = "cardforge.echo";
const PROGRAM: &str = "echo-plugin";

fn main() {
    let me = std::env::current_exe().unwrap();
    if me.file_stem().is_some_and(|n| n == PROGRAM) {
        return echo_plugin();
    }
    let only = std::env::args()
        .skip(1)
        .find(|a| !a.starts_with('-'))
        .unwrap_or_default();
    type Test = (&'static str, fn());
    let tests: &[Test] = &[
        ("official_keys_are_keys", official_keys_are_keys),
        (
            "only_official_unchanged_packages_install",
            only_official_unchanged_packages_install,
        ),
        ("a_manifest_must_make_sense", a_manifest_must_make_sense),
        ("it_updates_and_goes_back", it_updates_and_goes_back),
        (
            "downloads_are_checked_and_go_on",
            downloads_are_checked_and_go_on,
        ),
        ("it_runs_and_survives_a_crash", it_runs_and_survives_a_crash),
        ("changed_files_are_not_run", changed_files_are_not_run),
    ];
    // `cargo test` may ask for the list.
    if std::env::args().any(|a| a == "--list") {
        tests.iter().for_each(|(n, _)| println!("{n}: test"));
        return;
    }
    for (name, test) in tests.iter().filter(|(n, _)| n.contains(&only)) {
        println!("test {name} ...");
        test();
    }
    println!("plugins: all passed");
}

/// The test plugin's program.
fn echo_plugin() {
    let mut hello = Value::Null;
    let say = |v: Value| {
        let mut out = std::io::stdout().lock();
        writeln!(out, "{v}").unwrap();
        out.flush().unwrap();
    };
    eprintln!("echo plugin started");
    for line in std::io::stdin().lock().lines() {
        let m: Value = serde_json::from_str(&line.unwrap()).unwrap();
        let id = &m["id"];
        match m["method"].as_str() {
            Some("hello") => {
                hello = m["params"].clone();
                say(json!({"id": id, "result": {}}));
            }
            Some("echo") => match m["params"]["do"].as_str() {
                Some("crash") => std::process::exit(3),
                Some("refuse") => say(json!({"id": id, "error": "not today"})),
                Some("silence") => {}
                Some("noise") => {
                    println!("this is not JSON");
                    say(json!({"id": 9999, "result": "nobody asked"}));
                    say(json!({"id": id, "progress": {"done": 1}}));
                    say(json!({"id": id, "result": hello}));
                }
                _ => say(json!({"id": id, "result": m["params"]})),
            },
            _ => {}
        }
    }
}

struct World {
    dir: tempfile::TempDir,
    key: PublisherKey,
    host: Host,
}

fn sha(b: &[u8]) -> String {
    format!("sha256:{}", hex::encode(Sha256::digest(b)))
}

const MODEL: &[u8] = b"a very small model";

impl World {
    fn new() -> World {
        let dir = tempfile::tempdir().unwrap();
        let key = PublisherKey::generate("Official").unwrap();
        let host = Host::trusting(
            dir.path().join("plugins"),
            RunsIn::Studio,
            vec![key.public_key()],
        );
        World { dir, key, host }
    }

    fn manifest(version: &str) -> Value {
        let system = platform();
        json!({
            "manifestVersion": 1, "id": ID, "name": "Echo", "version": version,
            "minAppVersion": "0.1.0", "hostApi": "^1.0", "runsIn": ["studio"],
            "programs": {system.clone(): format!("bin/{system}/{PROGRAM}{}", std::env::consts::EXE_SUFFIX)},
            "offers": ["echo"], "access": ["project.setup"],
            "downloads": [{"id": "model", "name": "Model", "size": MODEL.len(), "hash": sha(MODEL), "url": "https://example.com/model"}],
            "laterSetting": true
        })
    }

    fn unsigned(&self, manifest: &Value, program: bool) -> CoreResult<PathBuf> {
        let folder = self
            .dir
            .path()
            .join(format!("src-{}", uuid::Uuid::new_v4()));
        let bin = folder.join("bin").join(platform());
        std::fs::create_dir_all(&bin).unwrap();
        let exe = bin.join(format!("{PROGRAM}{}", std::env::consts::EXE_SUFFIX));
        if program {
            std::fs::copy(std::env::current_exe().unwrap(), exe).unwrap();
        } else {
            std::fs::write(exe, b"not a program").unwrap();
        }
        std::fs::write(folder.join("README.md"), "Says back what it hears.").unwrap();
        std::fs::write(folder.join("plugin.json"), manifest.to_string()).unwrap();
        let out = folder.with_extension("unsigned");
        package::build(&folder, &out)?;
        Ok(out)
    }

    fn signed_by(&self, key: &PublisherKey, version: &str, program: bool) -> PathBuf {
        let unsigned = self.unsigned(&Self::manifest(version), program).unwrap();
        let out = unsigned.with_extension("cfplugin");
        package::sign(&unsigned, &out, key).unwrap();
        out
    }

    fn package(&self, version: &str) -> PathBuf {
        self.signed_by(&self.key, version, false)
    }

    fn ask(&self, params: Value) -> CoreResult<Value> {
        self.host.ask(
            "echo",
            &[Access::Setup],
            params,
            Duration::from_secs(20),
            &AtomicBool::new(false),
            &mut |_| {},
        )
    }

    fn nothing_kept(&self) {
        assert!(self.host.store.list().unwrap().is_empty());
        let left: Vec<_> = std::fs::read_dir(self.dir.path().join("plugins"))
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.file_name())
            .collect();
        assert!(left.iter().all(|n| n == "state.json"), "{left:?}");
    }
}

/// The error of a call that must fail.
fn error<T>(r: CoreResult<T>) -> String {
    match r {
        Ok(_) => panic!("this should have been refused"),
        Err(e) => e.to_string(),
    }
}

fn has(message: &str, part: &str) {
    assert!(message.contains(part), "expected \"{part}\" in: {message}");
}

/// Copy a package, changing or leaving out files on the way.
fn rewrite(
    from: &Path,
    change: impl Fn(&str, Vec<u8>) -> Option<Vec<u8>>,
    add: Option<(&str, &[u8])>,
) -> PathBuf {
    let out = from.with_extension(format!("{}.cfplugin", uuid::Uuid::new_v4()));
    let mut zip = zip::ZipArchive::new(std::fs::File::open(from).unwrap()).unwrap();
    let mut z = zip::ZipWriter::new(std::fs::File::create(&out).unwrap());
    let opt = zip::write::SimpleFileOptions::default();
    for i in 0..zip.len() {
        let mut e = zip.by_index(i).unwrap();
        let name = e.name().unwrap().to_string();
        let mut b = Vec::new();
        e.read_to_end(&mut b).unwrap();
        if let Some(b) = change(&name, b) {
            z.start_file(name, opt).unwrap();
            z.write_all(&b).unwrap();
        }
    }
    if let Some((name, b)) = add {
        z.start_file(name, opt).unwrap();
        z.write_all(b).unwrap();
    }
    z.finish().unwrap();
    out
}

fn official_keys_are_keys() {
    use base64::Engine;
    for k in official_keys() {
        assert_eq!(
            base64::engine::general_purpose::STANDARD
                .decode(&k)
                .unwrap()
                .len(),
            32,
            "{k}"
        );
    }
}

fn only_official_unchanged_packages_install() {
    let w = World::new();
    let store = &w.host.store;
    let good = w.package("1.0.0");
    let same = |_: &str, b: Vec<u8>| Some(b);

    has(
        &error(
            w.host
                .install(&w.unsigned(&World::manifest("1.0.0"), false).unwrap()),
        ),
        "not signed",
    );
    let stranger = PublisherKey::generate("Someone").unwrap();
    has(
        &error(w.host.install(&w.signed_by(&stranger, "1.0.0", false))),
        "not an official",
    );
    // The official key's name on a stranger's signature.
    let theirs = w.signed_by(&stranger, "1.0.0", false);
    let (mine, other) = (w.key.public_key(), stranger.public_key());
    let forged = rewrite(
        &theirs,
        |n, b| {
            Some(if n == "plugin.sig" {
                String::from_utf8(b)
                    .unwrap()
                    .replace(&other, &mine)
                    .into_bytes()
            } else {
                b
            })
        },
        None,
    );
    has(
        &error(w.host.install(&forged)),
        "changed after it was signed",
    );
    let renamed = rewrite(
        &good,
        |n, b| {
            Some(if n == "plugin.json" {
                String::from_utf8(b)
                    .unwrap()
                    .replace("Echo", "Ohce")
                    .into_bytes()
            } else {
                b
            })
        },
        None,
    );
    has(
        &error(w.host.install(&renamed)),
        "changed after it was signed",
    );
    let swapped = rewrite(
        &good,
        |n, b| {
            Some(if n.starts_with("bin/") {
                b"evil".to_vec()
            } else {
                b
            })
        },
        None,
    );
    has(
        &error(w.host.install(&swapped)),
        "changed after it was signed",
    );
    has(
        &error(
            w.host
                .install(&rewrite(&good, same, Some(("data/extra", b"x")))),
        ),
        "was added",
    );
    has(
        &error(
            w.host
                .install(&rewrite(&good, same, Some(("../escape", b"x")))),
        ),
        "not part of the plugin format",
    );
    has(
        &error(w.host.install(&rewrite(
            &good,
            |n, b| (n != "README.md").then_some(b),
            None,
        ))),
        "missing",
    );
    let text = w.dir.path().join("note.txt");
    std::fs::write(&text, "hello").unwrap();
    has(&error(w.host.install(&text)), "not a zip");
    w.nothing_kept();

    // A changed package can't be signed either.
    has(
        &error(package::sign(
            &swapped,
            &w.dir.path().join("x.cfplugin"),
            &w.key,
        )),
        "changed",
    );

    let offer = store.inspect(&good).unwrap();
    assert!(offer.problem.is_none() && offer.replaces.is_none());
    let i = w.host.install(&good).unwrap();
    assert!(i.usable());
    assert_eq!(i.manifest.unwrap().other["laterSetting"], json!(true));
    has(&error(w.host.install(&good)), "already installed");
    w.host.remove(ID).unwrap();
    w.nothing_kept();

    // The Player does not take a plugin made for the studio only.
    let player = Host::trusting(
        w.dir.path().join("player"),
        RunsIn::Player,
        vec![w.key.public_key()],
    );
    has(&error(player.install(&good)), "works only in Homebrew");
    // Without the key, an installed plugin is not used.
    w.host.install(&good).unwrap();
    let none = Host::trusting(w.dir.path().join("plugins"), RunsIn::Studio, vec![]);
    has(
        &none.store.get(ID).unwrap().problem.unwrap(),
        "not an official",
    );
    assert!(none.offering("echo").unwrap().is_none());
}

fn a_manifest_must_make_sense() {
    let w = World::new();
    let bad = |key: &str, v: Value| {
        let mut m = World::manifest("1.0.0");
        m[key] = v;
        error(w.unsigned(&m, false))
    };
    has(&bad("id", json!("someone.echo")), "official plugin id");
    has(&bad("version", json!("one")), "version");
    has(&bad("runsIn", json!([])), "where it runs");
    has(&bad("programs", json!({})), "no program");
    has(
        &bad("programs", json!({"windows-x86_64": "../x.exe"})),
        "not in bin",
    );
    has(&bad("hosts", json!(["https://example.com"])), "host name");
    has(
        &bad(
            "downloads",
            json!([{"id": "m", "name": "M", "size": 1, "hash": sha(b"x"), "url": "http://example.com/m"}]),
        ),
        "described fully",
    );
    for (key, v, why) in [
        ("minAppVersion", json!("99.0.0"), "needs Homebrew 99"),
        ("hostApi", json!("^9"), "another version"),
    ] {
        let mut m = World::manifest("1.0.0");
        m[key] = v;
        let u = w.unsigned(&m, false).unwrap();
        let s = u.with_extension("cfplugin");
        package::sign(&u, &s, &w.key).unwrap();
        has(&w.host.store.inspect(&s).unwrap().problem.unwrap(), why);
        has(&error(w.host.install(&s)), why);
    }
    w.nothing_kept();
}

fn it_updates_and_goes_back() {
    let w = World::new();
    w.host.install(&w.package("1.0.0")).unwrap();
    w.host
        .store
        .import_download(ID, "model", &model_file(&w), &mut |_| true)
        .unwrap();
    w.host.set_on(ID, false).unwrap();
    let new = w.package("1.1.0");
    assert_eq!(
        w.host.store.inspect(&new).unwrap().replaces.as_deref(),
        Some("1.0.0")
    );
    let i = w.host.install(&new).unwrap();
    assert_eq!(
        (i.version.as_str(), i.previous.as_deref(), i.on),
        ("1.1.0", Some("1.0.0"), false)
    );
    assert!(i.downloads[0].ready, "a download both versions use is kept");
    has(&error(w.host.install(&w.package("1.0.5"))), "newer version");
    let versions = || {
        std::fs::read_dir(w.dir.path().join("plugins").join(ID).join("versions"))
            .unwrap()
            .count()
    };
    w.host.install(&w.package("1.2.0")).unwrap();
    assert_eq!(versions(), 2, "only one earlier version is kept");
    let i = w.host.go_back(ID).unwrap();
    assert_eq!((i.version.as_str(), i.previous), ("1.1.0", None));
    assert_eq!(versions(), 1);
    has(&error(w.host.go_back(ID)), "no earlier version");
}

fn model_file(w: &World) -> PathBuf {
    let p = w.dir.path().join("model.gguf");
    std::fs::write(&p, MODEL).unwrap();
    p
}

fn downloads_are_checked_and_go_on() {
    let w = World::new();
    let store = &w.host.store;
    w.host.install(&w.package("1.0.0")).unwrap();
    let ready = || store.get(ID).unwrap().downloads[0].ready;
    let wrong = w.dir.path().join("wrong");
    std::fs::write(&wrong, vec![b'x'; MODEL.len()]).unwrap();
    has(
        &error(store.import_download(ID, "model", &wrong, &mut |_| true)),
        "not the file",
    );
    assert!(!ready());
    // The connection drops after 5 bytes; the next try goes on from there.
    has(
        &error(store.receive(ID, "model", &mut &MODEL[..5], 0, &mut |_| true)),
        "stopped early",
    );
    assert_eq!(store.download_start(ID, "model").unwrap().1, 5);
    has(
        &error(store.receive(ID, "model", &mut &MODEL[5..], 5, &mut |_| false)),
        "cancelled",
    );
    assert_eq!(store.download_start(ID, "model").unwrap().1, 5);
    store
        .receive(ID, "model", &mut &MODEL[5..], 5, &mut |_| true)
        .unwrap();
    assert!(ready());
    store.remove_download(ID, "model").unwrap();
    assert!(!ready());
    let mut long = MODEL.to_vec();
    long.push(0);
    has(
        &error(store.receive(ID, "model", &mut &long[..], 0, &mut |_| true)),
        "not the file",
    );
    assert_eq!(store.download_start(ID, "model").unwrap().1, 0);
}

fn it_runs_and_survives_a_crash() {
    let w = World::new();
    has(&error(w.ask(json!({}))), "no plugin");
    w.host.install(&w.signed_by(&w.key, "1.0.0", true)).unwrap();
    w.host
        .store
        .import_download(ID, "model", &model_file(&w), &mut |_| true)
        .unwrap();
    assert_eq!(w.ask(json!({"say": "hé"})).unwrap(), json!({"say": "hé"}));
    has(&error(w.ask(json!({"do": "refuse"}))), "not today");

    let mut seen = vec![];
    let hello = w
        .host
        .ask(
            "echo",
            &[],
            json!({"do": "noise"}),
            Duration::from_secs(20),
            &AtomicBool::new(false),
            &mut |p| seen.push(p),
        )
        .unwrap();
    assert_eq!(seen, [json!({"done": 1})]);
    let model = hello["downloads"]["model"].as_str().unwrap();
    assert_eq!(std::fs::read(model).unwrap(), MODEL);
    has(
        &error(w.host.ask(
            "echo",
            &[Access::Cards],
            json!({}),
            Duration::from_secs(5),
            &AtomicBool::new(false),
            &mut |_| {},
        )),
        "did not ask",
    );

    has(
        &error(w.ask(json!({"do": "crash"}))),
        "stopped unexpectedly",
    );
    assert_eq!(w.ask(json!(1)).unwrap(), json!(1), "it starts again");

    let quick = w.host.ask(
        "echo",
        &[],
        json!({"do": "silence"}),
        Duration::from_millis(300),
        &AtomicBool::new(false),
        &mut |_| {},
    );
    has(&error(quick), "too long");
    let cancel = AtomicBool::new(false);
    std::thread::scope(|s| {
        s.spawn(|| {
            std::thread::sleep(Duration::from_millis(200));
            cancel.store(true, Ordering::Relaxed);
        });
        let r = w.host.ask(
            "echo",
            &[],
            json!({"do": "silence"}),
            Duration::from_secs(20),
            &cancel,
            &mut |_| {},
        );
        has(&error(r), "cancelled");
    });

    w.host.set_on(ID, false).unwrap();
    has(&error(w.ask(json!(1))), "no plugin");
    w.host.set_on(ID, true).unwrap();
    assert_eq!(w.ask(json!(2)).unwrap(), json!(2));
    let t = Instant::now();
    w.host.stop_all();
    assert!(
        t.elapsed() < Duration::from_secs(2),
        "it ends when its input closes"
    );
    // Removing works while it runs.
    w.ask(json!(3)).unwrap();
    w.host.remove(ID).unwrap();
    w.nothing_kept();
}

fn changed_files_are_not_run() {
    let w = World::new();
    w.host.install(&w.package("1.0.0")).unwrap();
    let dir = w.dir.path().join("plugins").join(ID).join("versions/1.0.0");
    let exe = dir
        .join("bin")
        .join(platform())
        .join(format!("{PROGRAM}{}", std::env::consts::EXE_SUFFIX));
    std::fs::write(&exe, b"something else").unwrap();
    has(&error(w.ask(json!(1))), "were changed");
    std::fs::remove_file(dir.join("plugin.sig")).unwrap();
    has(
        &w.host.store.get(ID).unwrap().problem.unwrap(),
        "not signed",
    );
    // Installing the same version again mends it.
    assert!(w.host.install(&w.package("1.0.0")).unwrap().usable());
}
