//! Live updates: how a published game finds new versions, news and changed
//! events online. The creator keeps a few files at a web address of their
//! own; nothing here talks to the network (see the `cardforge-web` crate).
//!
//! The address is part of the published game (`live` in `game.json`), so
//! only the creator chooses where players look. What lies there:
//!
//! | File | What |
//! |---|---|
//! | [`LIVE_FILE`] | A [`LiveFile`], signed with the publisher key |
//! | `<game>-<version>-<n>.bin` | The newest `.cfgame`, cut into parts that free web hosts accept |
//! | `index.html` | A page for people who open the address in a browser |
//!
//! The installed game accepts only files signed by its own publisher, for
//! its own id, and never an older one than it has already seen.

use crate::addons::package::hash_bytes;
use crate::error::{CoreError, CoreResult, IoContext};
use crate::fsutil::{now_iso, read_json, write_json_atomic};
use crate::project::{Project, APP_VERSION};
use crate::publish::{self, game, key};
use crate::setup::dates::Dates;
use crate::setup::model::GameRules;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

pub const LIVE_FILE: &str = "homebrew-live.json";
pub const LIVE_FORMAT: &str = "cardforge.live";
pub const LIVE_FORMAT_VERSION: u32 = 1;
/// The largest [`LIVE_FILE`] that is read.
pub const MAX_LIVE_FILE: u64 = 1024 * 1024;
/// Free web hosts refuse files over 25 MB, and some stall over 10 MB.
pub const PART_SIZE: usize = 8 * 1024 * 1024;
const MAX_PART: u64 = 64 * 1024 * 1024;
const MAX_PARTS: usize = 1000;
const MAX_GAME: u64 = 1024 * 1024 * 1024;

pub const MAX_NEWS: usize = 20;
const MAX_TITLE: usize = 120;
const MAX_TEXT: usize = 2000;
const MAX_ADDRESS: usize = 300;

/// The creator's side, kept in the project.
pub const SETTINGS_FILE: &str = "live-updates.json";
/// The folder to upload, inside [`folder`].
pub const UPLOAD_FOLDER: &str = "upload-this-folder";
const HOW_TO_FILE: &str = "HOW TO UPLOAD.txt";
const HOW_TO: &str = include_str!("updates_how_to.txt");

fn refuse(msg: impl Into<String>) -> CoreError {
    CoreError::Validation(msg.into())
}

// ------------------------------------------------------------- the address

/// The address as games keep it: `https://…/`. People paste all sorts of
/// things, such as the address of the page they just looked at.
pub fn check_address(text: &str) -> Result<String, String> {
    let mut s = text.trim().to_string();
    if s.is_empty() {
        return Err("enter the web address of your site".into());
    }
    if !s.contains("://") {
        s = format!("https://{s}");
    }
    if s.len() > MAX_ADDRESS || s.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("this is not a web address".into());
    }
    let (scheme, rest) = s.split_once("://").unwrap_or_default();
    let scheme = scheme.to_ascii_lowercase();
    let rest = rest.split(['?', '#']).next().unwrap_or_default();
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    let host = host.to_ascii_lowercase();
    let (name, port) = host.split_once(':').unwrap_or((&host, ""));
    // A test server on this computer, in development builds only.
    let here = cfg!(debug_assertions) && (name == "127.0.0.1" || name == "localhost");
    if scheme != "https" && !(scheme == "http" && here) {
        return Err("the address has to begin with https://".into());
    }
    let letters = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '.';
    if name.is_empty()
        || !name.chars().all(letters)
        || !(name.trim_end_matches('.').contains('.') || here)
        || !port.chars().all(|c| c.is_ascii_digit())
    {
        return Err("this is not a web address, such as https://my-game.pages.dev".into());
    }
    if path.contains('\\') || path.split('/').any(|p| p == "." || p == "..") {
        return Err("this is not a web address".into());
    }
    let mut path = path.trim_matches('/').to_string();
    for page in ["index.html", LIVE_FILE] {
        if let Some(p) = path.strip_suffix(page) {
            if p.is_empty() || p.ends_with('/') {
                path = p.trim_matches('/').to_string();
            }
        }
    }
    let end = if path.is_empty() { "" } else { "/" };
    Ok(format!("{scheme}://{host}/{path}{end}"))
}

/// The part of an address people know a site by.
pub fn host_of(address: &str) -> &str {
    let rest = address.split_once("://").map_or(address, |(_, r)| r);
    rest.split('/').next().unwrap_or(rest)
}

/// What a published game says about its updates, in its manifest.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LiveAddress {
    pub address: String,
}

// ----------------------------------------------------------- the live file

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct NewsItem {
    /// Stable, so nobody is told twice.
    pub id: String,
    pub at: String,
    pub title: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub text: String,
}

/// What the creator made of an event or a shop item after publishing.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum Switch {
    Off,
    /// On from one day to another; empty: no beginning or end.
    On {
        #[serde(default, skip_serializing_if = "String::is_empty")]
        from: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        until: String,
    },
}

/// The last day of what is switched off: long over.
const LONG_OVER: &str = "2000-01-01";

impl Switch {
    fn dates(&self) -> Dates {
        match self {
            Switch::Off => Dates {
                until: LONG_OVER.into(),
                ..Dates::default()
            },
            Switch::On { from, until } => Dates {
                from: from.clone(),
                until: until.clone(),
                yearly: false,
            },
        }
    }
}

/// Events and card packs by id and shop items by `shop id/item id`, unlike
/// how they were published. Decks for sale go by id in the project and by
/// name in the live file: installed games give decks ids of their own.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct Switches {
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub events: BTreeMap<String, Switch>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub items: BTreeMap<String, Switch>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub packs: BTreeMap<String, Switch>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub decks: BTreeMap<String, Switch>,
    /// Looks with a price of their own: only off, they have no days.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub looks: BTreeMap<String, Switch>,
}

impl Switches {
    pub fn is_empty(&self) -> bool {
        *self == Switches::default()
    }

    /// Only days change, never cards or rules, so two players can still
    /// play each other. Switches for what this version lacks do nothing.
    /// `deck_name` tells the name of a deck for sale.
    pub fn apply(&self, rules: &mut GameRules, deck_name: impl Fn(&str) -> Option<String>) {
        for e in &mut rules.live.events {
            if let Some(s) = self.events.get(&e.id) {
                e.dates = s.dates();
            }
        }
        // Everything an event holds follows its days.
        crate::setup::live::stamp(rules);
        let mut not_sold: HashSet<String> = (self.looks.iter())
            .filter(|(_, s)| **s == Switch::Off)
            .map(|(id, _)| id.clone())
            .collect();
        let by_event: HashSet<String> = (rules.live.events.iter())
            .filter(|e| self.events.contains_key(&e.id))
            .flat_map(|e| e.items.iter().cloned())
            .collect();
        for shop in &mut rules.campaigns.shops {
            for i in &mut shop.items {
                let id = format!("{}/{}", shop.id, i.id);
                let own = self.items.get(&id);
                if let Some(s) = own {
                    i.dates = s.dates();
                }
                // A look with a price of its own would stay on sale.
                let switched = own.is_some() || by_event.contains(&id);
                if let (true, false, Some(look)) = (switched, i.dates.is_default(), i.only_look()) {
                    not_sold.insert(look.into());
                }
            }
        }
        for l in &mut rules.progression.looks {
            if not_sold.contains(&l.id) {
                l.price = None;
            }
        }
        for p in &mut rules.packs.packs {
            if let Some(s) = self.packs.get(&p.id) {
                p.dates = s.dates();
            }
        }
        for d in &mut rules.packs.shop.decks {
            let name = deck_name(&d.deck_id);
            if let Some(s) = name.and_then(|n| self.decks.get(&n)) {
                d.dates = s.dates();
            }
        }
    }

    /// As the live file has them: decks by the name they have in `game`.
    fn for_players(&self, game: &game::VerifiedGame, project: &Project) -> CoreResult<Switches> {
        let mine = crate::decks::list(project.db())?;
        let name = |id: &String| {
            let published = game.decks.iter().find(|d| d.id.as_ref() == Some(id));
            // Demo decks go by another id once published.
            published
                .map(|d| d.name.clone())
                .or_else(|| mine.iter().find(|d| d.id == *id).map(|d| d.name.clone()))
        };
        Ok(Switches {
            decks: (self.decks.iter())
                .filter_map(|(id, s)| Some((name(id)?, s.clone())))
                .collect(),
            ..self.clone()
        })
    }

    fn check(&self) -> CoreResult<()> {
        let all = (self.events.iter())
            .chain(&self.items)
            .chain(&self.packs)
            .chain(&self.decks)
            .chain(&self.looks);
        for (id, s) in all {
            if id.is_empty() || id.len() > 200 {
                return Err(refuse("a switch names nothing in the game"));
            }
            if *s != Switch::Off {
                s.dates()
                    .check("a switched event or item")
                    .map_err(refuse)?;
            }
        }
        Ok(())
    }
}

/// When games look at the address again, besides when they open.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct Checks {
    /// The game waits for the answer when it opens, under the words
    /// "Connecting to server". Without it, it looks in the background.
    pub at_start: bool,
    /// Before every online match, and whenever a shop opens.
    pub again: bool,
    /// Online matches need the newest version.
    pub newest_only: bool,
}

impl Checks {
    pub fn is_default(&self) -> bool {
        *self == Checks::default()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Part {
    pub file: String,
    pub size: u64,
    /// `sha256:<hex>`
    pub hash: String,
}

/// The newest version of the game.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Release {
    pub version: String,
    /// The package hash of the whole `.cfgame`.
    pub package_hash: String,
    pub size: u64,
    pub published_at: String,
    pub min_app_version: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub notes: String,
    pub parts: Vec<Part>,
}

/// Everything players are told, signed as a whole.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LiveFile {
    pub format: String,
    pub format_version: u32,
    pub game_id: String,
    /// Grows with every file made, so an older one can't be passed off as new.
    pub sequence: u64,
    pub made_at: String,
    pub release: Release,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub news: Vec<NewsItem>,
    #[serde(default, skip_serializing_if = "Switches::is_empty")]
    pub switches: Switches,
    #[serde(default, skip_serializing_if = "Checks::is_default")]
    pub checks: Checks,
}

/// What lies on the web: the exact text that was signed, and the signature.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Envelope {
    format: String,
    format_version: u32,
    algorithm: String,
    public_key: String,
    signature: String,
    content: String,
}

fn seal(f: &LiveFile, signer: &key::PublisherKey) -> CoreResult<Vec<u8>> {
    let json = |e: serde_json::Error| CoreError::Other(e.to_string());
    let content = serde_json::to_string(f).map_err(json)?;
    serde_json::to_vec_pretty(&Envelope {
        format: LIVE_FORMAT.into(),
        format_version: LIVE_FORMAT_VERSION,
        algorithm: "ed25519".into(),
        public_key: signer.public_key(),
        signature: signer.sign(content.as_bytes()),
        content,
    })
    .map_err(json)
}

/// A part's name goes into an address: nothing that could lead elsewhere.
fn part_name_ok(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 200
        && !s.starts_with('.')
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// Read a downloaded [`LIVE_FILE`]: signed by `public_key`, for `game_id`.
pub fn open_live_file(bytes: &[u8], game_id: &str, public_key: &str) -> CoreResult<LiveFile> {
    let e: Envelope = serde_json::from_slice(bytes)
        .ok()
        .filter(|e: &Envelope| e.format == LIVE_FORMAT)
        .ok_or_else(|| refuse("what lies at the game's web address is not an update file"))?;
    let newer = || refuse("the update file was made for a newer Homebrew Player");
    if e.format_version > LIVE_FORMAT_VERSION {
        return Err(newer());
    }
    if e.public_key.trim() != public_key.trim() {
        return Err(refuse(
            "the update file is signed by a different publisher; it was ignored",
        ));
    }
    if !key::verify(public_key, e.content.as_bytes(), &e.signature) {
        return Err(refuse(
            "the update file was changed after it was signed; it was ignored",
        ));
    }
    let f: LiveFile = serde_json::from_str(&e.content)
        .map_err(|e| refuse(format!("the update file can't be read: {e}")))?;
    // The publisher key signs games too; only a live file says this.
    if f.format != LIVE_FORMAT || f.format_version > LIVE_FORMAT_VERSION {
        return Err(newer());
    }
    if f.game_id != game_id {
        return Err(refuse("the update file is for a different game"));
    }
    let r = &f.release;
    let total: u64 = r.parts.iter().map(|p| p.size.min(MAX_GAME)).sum();
    if r.parts.is_empty()
        || r.parts.len() > MAX_PARTS
        || r.size > MAX_GAME
        || total != r.size
        || (r.parts.iter()).any(|p| !part_name_ok(&p.file) || p.size == 0 || p.size > MAX_PART)
    {
        return Err(refuse("the update file lists parts that can't be right"));
    }
    Ok(f)
}

/// One downloaded part, checked before the next is asked for.
pub fn check_part(part: &Part, bytes: &[u8]) -> CoreResult<()> {
    if bytes.len() as u64 != part.size || hash_bytes(bytes) != part.hash {
        return Err(refuse(format!(
            "\"{}\" did not arrive as its publisher made it",
            part.file
        )));
    }
    Ok(())
}

/// The put-together game is the one the live file names, from its
/// publisher; signature and contents are checked in full.
pub fn check_release(release: &Release, bytes: &[u8]) -> CoreResult<game::VerifiedGame> {
    let g = game::read_bytes(bytes)?;
    if g.package_hash != release.package_hash || g.manifest.version != release.version {
        return Err(refuse(
            "the downloaded game is not the version it was announced as",
        ));
    }
    Ok(g)
}

// --------------------------------------------------------- the creator's side

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct LiveSettings {
    /// New versions carry the address, so their players look there.
    pub enabled: bool,
    pub address: String,
    pub news: Vec<NewsItem>,
    pub switches: Switches,
    pub checks: Checks,
    /// Of the last live file made.
    pub sequence: u64,
    pub made_at: Option<String>,
    /// What that file told players, to see when there is more to upload.
    pub made_of: String,
}

impl Default for LiveSettings {
    fn default() -> Self {
        LiveSettings {
            enabled: false,
            address: String::new(),
            news: vec![],
            switches: Switches::default(),
            checks: Checks {
                at_start: true,
                again: true,
                newest_only: false,
            },
            sequence: 0,
            made_at: None,
            made_of: String::new(),
        }
    }
}

fn settings_path(project: &Project) -> PathBuf {
    project.root().join(SETTINGS_FILE)
}

pub fn settings(project: &Project) -> CoreResult<LiveSettings> {
    let p = settings_path(project);
    if p.exists() {
        read_json(&p)
    } else {
        Ok(LiveSettings::default())
    }
}

/// What goes into a game's manifest when it is published.
pub(crate) fn address_for_publish(project: &Project) -> CoreResult<Option<LiveAddress>> {
    let s = settings(project)?;
    Ok(s.enabled.then_some(LiveAddress { address: s.address }))
}

/// Save what the creator chose. What was made last is kept as it was.
pub fn save_settings(project: &Project, input: LiveSettings) -> CoreResult<LiveSettings> {
    project.ensure_writable()?;
    let old = settings(project)?;
    let mut s = LiveSettings {
        sequence: old.sequence,
        made_at: old.made_at,
        made_of: old.made_of,
        ..input
    };
    s.address = if s.address.trim().is_empty() && !s.enabled {
        String::new()
    } else {
        check_address(&s.address).map_err(refuse)?
    };
    if s.news.len() > MAX_NEWS {
        return Err(refuse(format!(
            "at most {MAX_NEWS} news at once; remove an old one"
        )));
    }
    let mut ids = HashSet::new();
    for n in &mut s.news {
        n.title = n.title.trim().into();
        n.text = n.text.trim().into();
        if n.title.is_empty() || n.title.chars().count() > MAX_TITLE {
            return Err(refuse(format!(
                "each piece of news needs a title of at most {MAX_TITLE} characters"
            )));
        }
        if n.text.chars().count() > MAX_TEXT {
            return Err(refuse(format!(
                "a piece of news has at most {MAX_TEXT} characters"
            )));
        }
        if n.id.is_empty() {
            n.id = uuid::Uuid::new_v4().simple().to_string();
        }
        if n.at.is_empty() {
            n.at = now_iso();
        }
        if !ids.insert(n.id.clone()) {
            return Err(refuse("two pieces of news have the same id"));
        }
    }
    s.switches.check()?;
    write_json_atomic(&settings_path(project), &s)?;
    Ok(s)
}

/// Where the folder to upload and its instructions are made.
pub fn folder(project: &Project) -> PathBuf {
    project.root().join("exports").join("live-updates")
}

/// Everything the Live screen shows.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LiveScreen {
    pub settings: LiveSettings,
    /// The version players would be offered; none: never published.
    pub version: Option<String>,
    /// Why no files can be made yet.
    pub blocked: Option<String>,
    /// The files made last say all there is to say.
    pub up_to_date: bool,
    /// The folder to upload, once it was made.
    pub folder: Option<PathBuf>,
}

/// The newest published `.cfgame`, if players who have it will look at the
/// address chosen now.
fn newest_game(project: &Project, s: &LiveSettings) -> CoreResult<(Vec<u8>, game::VerifiedGame)> {
    // Switched off, there is still one file to make: the one that tells the
    // copies players have.
    if !s.enabled && (s.made_at.is_none() || s.address.is_empty()) {
        return Err(refuse("live updates are switched off"));
    }
    let (file, hash) = publish::last_published(project)
        .ok_or_else(|| refuse("publish your game once, so there is something players can get"))?;
    if !file.is_file() {
        return Err(refuse(format!(
            "the game you published last is no longer at {}; publish a new version",
            file.display()
        )));
    }
    let bytes = std::fs::read(&file).at(&file)?;
    let g = game::read_bytes(&bytes)?;
    if g.package_hash != hash {
        return Err(refuse(format!(
            "{} is not the game you published last; publish a new version",
            file.display()
        )));
    }
    match &g.manifest.live {
        Some(l) if l.address == s.address => Ok((bytes, g)),
        Some(_) => Err(refuse(format!(
            "version {} still names your earlier web address; publish a new version, which will name the new one",
            g.manifest.version
        ))),
        // Whoever gets this version stops looking, as they should.
        None if !s.enabled => Ok((bytes, g)),
        None => Err(refuse(format!(
            "version {} was published before live updates were on, so it does not know where to look; publish a new version",
            g.manifest.version
        ))),
    }
}

/// The settings as players are told them. Switched off, the game goes back to
/// how it was published: no news, no switches, no waiting for the address.
fn told(s: &LiveSettings) -> LiveSettings {
    if s.enabled {
        return s.clone();
    }
    LiveSettings {
        news: vec![],
        switches: Switches::default(),
        checks: Checks::default(),
        ..s.clone()
    }
}

fn made_of(s: &LiveSettings, package_hash: &str) -> String {
    let s = told(s);
    let all = serde_json::json!([s.address, s.news, s.switches, s.checks, package_hash]);
    hash_bytes(all.to_string().as_bytes())
}

pub fn screen(project: &Project) -> CoreResult<LiveScreen> {
    let s = settings(project)?;
    let newest = newest_game(project, &s);
    let upload = folder(project).join(UPLOAD_FOLDER);
    let made = upload.join(LIVE_FILE).is_file();
    Ok(LiveScreen {
        up_to_date: made
            && newest
                .as_ref()
                .is_ok_and(|(_, g)| s.made_of == made_of(&s, &g.package_hash)),
        version: publish::last_version(project),
        blocked: newest.err().map(|e| match e {
            CoreError::Validation(m) => m,
            other => other.to_string(),
        }),
        folder: upload.is_dir().then_some(upload),
        settings: s,
    })
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

const PAGE_SAYS: &str = "Updates for this game are kept here.";
const STARTER_SAYS: &str = "This site is ready. Copy its address into Homebrew.";

fn page(name: &str, text: &str) -> String {
    let (name, text) = (escape(name), escape(text));
    format!(
        "<!doctype html>\n<html lang=\"en\">\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width\">\n<title>{name}</title>\n<body style=\"font-family: sans-serif; max-width: 34em; margin: 4em auto; padding: 0 1em\">\n<h1>{name}</h1>\n<p>{text}</p>\n</body>\n</html>\n"
    )
}

/// Put `files` in the folder to upload, in place of what was there.
fn write_folder(project: &Project, files: &[(String, Vec<u8>)]) -> CoreResult<PathBuf> {
    let dir = folder(project);
    std::fs::create_dir_all(&dir).at(&dir)?;
    let staging = dir.join(".making");
    if staging.exists() {
        std::fs::remove_dir_all(&staging).at(&staging)?;
    }
    std::fs::create_dir(&staging).at(&staging)?;
    for (name, bytes) in files {
        let p = staging.join(name);
        std::fs::write(&p, bytes).at(&p)?;
    }
    let how = dir.join(HOW_TO_FILE);
    std::fs::write(&how, HOW_TO.replace("\r\n", "\n").replace('\n', "\r\n")).at(&how)?;
    let upload = dir.join(UPLOAD_FOLDER);
    if upload.exists() {
        std::fs::remove_dir_all(&upload).at(&upload)?;
    }
    std::fs::rename(&staging, &upload).at(&upload)?;
    Ok(upload)
}

/// A folder with one page, to open a site and learn its address before
/// there is a game to put there.
pub fn make_starter(project: &Project) -> CoreResult<PathBuf> {
    project.ensure_writable()?;
    if folder(project).join(UPLOAD_FOLDER).join(LIVE_FILE).exists() {
        return Err(refuse(
            "the update files are already made; upload those instead",
        ));
    }
    let html = page(&project.manifest().name, STARTER_SAYS);
    write_folder(project, &[("index.html".into(), html.into_bytes())])
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MadeFolder {
    pub folder: PathBuf,
    pub version: String,
    pub files: usize,
    pub size: u64,
}

/// Make the folder to upload: the newest game in parts, the signed live
/// file and a page for people.
pub fn make(project: &Project, signer: &key::PublisherKey) -> CoreResult<MadeFolder> {
    project.ensure_writable()?;
    let mut s = settings(project)?;
    let (bytes, g) = newest_game(project, &s)?;
    let m = &g.manifest;
    if m.publisher.public_key != signer.public_key() {
        return Err(refuse(
            "your last version was signed with a different publisher key; players accept updates only from that one",
        ));
    }
    let slug = crate::addons::export::slug(&m.name);
    let slug = if slug.is_empty() { "game" } else { &slug };
    let version: String = (m.version.chars())
        .map(|c| {
            if part_name_ok(&c.to_string()) || c == '.' {
                c
            } else {
                '-'
            }
        })
        .collect();
    let mut files: Vec<(String, Vec<u8>)> = (bytes.chunks(PART_SIZE).enumerate())
        .map(|(n, b)| (format!("{slug}-{version}-{}.bin", n + 1), b.to_vec()))
        .collect();
    // The clock helps when an older copy of the project is used again.
    let clock = chrono::Utc::now().timestamp().max(0) as u64;
    let made_at = now_iso();
    let notes = (m.whats_new.iter().flat_map(|w| &w.notes))
        .rfind(|n| n.version == m.version)
        .map(|n| n.text.clone());
    let tell = told(&s);
    let live = LiveFile {
        format: LIVE_FORMAT.into(),
        format_version: LIVE_FORMAT_VERSION,
        game_id: m.id.clone(),
        sequence: clock.max(s.sequence + 1),
        made_at: made_at.clone(),
        release: Release {
            version: m.version.clone(),
            package_hash: g.package_hash.clone(),
            size: bytes.len() as u64,
            published_at: m.published_at.clone(),
            min_app_version: m.compatibility.min_app_version.clone(),
            notes: notes.unwrap_or_default(),
            parts: (files.iter())
                .map(|(file, b)| Part {
                    file: file.clone(),
                    size: b.len() as u64,
                    hash: hash_bytes(b),
                })
                .collect(),
        },
        news: tell.news,
        switches: tell.switches.for_players(&g, project)?,
        checks: tell.checks,
    };
    let sealed = seal(&live, signer)?;
    // Read it back exactly as players will.
    open_live_file(&sealed, &m.id, &signer.public_key())?;
    files.push((LIVE_FILE.into(), sealed));
    let text = format!(
        "{PAGE_SAYS} Players get version {} through the game itself.",
        m.version
    );
    files.push(("index.html".into(), page(&m.name, &text).into_bytes()));
    let folder = write_folder(project, &files)?;
    s.sequence = live.sequence;
    s.made_at = Some(made_at);
    s.made_of = made_of(&s, &g.package_hash);
    write_json_atomic(&settings_path(project), &s)?;
    Ok(MadeFolder {
        folder,
        version: m.version.clone(),
        files: files.len(),
        size: files.iter().map(|(_, b)| b.len() as u64).sum(),
    })
}

/// The live file in `dir`, unchecked; none: there is no such file.
fn live_file_in(dir: &Path) -> CoreResult<Option<LiveFile>> {
    let p = dir.join(LIVE_FILE);
    if !p.is_file() {
        return Ok(None);
    }
    let bytes = std::fs::read(&p).at(&p)?;
    let e: Option<Envelope> = serde_json::from_slice(&bytes).ok();
    Ok(e.and_then(|e| serde_json::from_str(&e.content).ok()))
}

/// The folder of a web site kept on this computer that `address` shows, when
/// `picked` is the top of its git repository.
pub fn site_folder(picked: &Path, address: &str) -> PathBuf {
    let path = address
        .split_once("://")
        .and_then(|(_, rest)| rest.split_once('/'))
        .map_or("", |(_, p)| p.trim_matches('/'));
    let inside = picked.join(path);
    if !path.is_empty() && picked.join(".git").exists() && inside.is_dir() {
        inside
    } else {
        picked.into()
    }
}

/// Put the files made last into a web site's folder on this computer. Only
/// Homebrew's own files there are replaced or removed.
pub fn copy_to_site(project: &Project, site: &Path) -> CoreResult<()> {
    let from = folder(project).join(UPLOAD_FOLDER);
    let new = live_file_in(&from)?.ok_or_else(|| refuse("make the update files first"))?;
    if !site.is_dir() {
        return Err(refuse(format!(
            "the folder of your site is no longer at {}; choose it again",
            site.display()
        )));
    }
    // Copying a folder onto itself would empty its files.
    let (here, there) = (project.root().canonicalize(), site.canonicalize());
    if let (Ok(here), Ok(there)) = (here, there) {
        if there.starts_with(&here) {
            return Err(refuse(
                "choose the folder of your web site, not one inside this project",
            ));
        }
    }
    let old = live_file_in(site)?;
    if old.as_ref().is_some_and(|o| o.game_id != new.game_id) {
        return Err(refuse(format!(
            "{} has the updates of another game; choose another folder",
            site.display()
        )));
    }
    let copy = |name: &str| -> CoreResult<()> {
        let bytes = std::fs::read(from.join(name)).at(from.join(name))?;
        crate::fsutil::atomic_write(&site.join(name), &bytes)
    };
    for p in &new.release.parts {
        copy(&p.file)?;
    }
    let page = site.join("index.html");
    let ours = !page.exists()
        || std::fs::read_to_string(&page)
            .is_ok_and(|t| t.contains(PAGE_SAYS) || t.contains(STARTER_SAYS));
    if ours {
        copy("index.html")?;
    }
    // Last, so it never names files that are not there yet.
    copy(LIVE_FILE)?;
    for p in old.iter().flat_map(|o| &o.release.parts) {
        let still = new.release.parts.iter().any(|n| n.file == p.file);
        if !still && part_name_ok(&p.file) && p.file.ends_with(".bin") {
            let _ = std::fs::remove_file(site.join(&p.file));
        }
    }
    Ok(())
}

/// The live file made last, to compare with the one that is online.
pub fn made_live_file(project: &Project) -> CoreResult<LiveFile> {
    let (id, _) = publish::published_game(project)
        .ok_or_else(|| refuse("publish your game and make the update files first"))?;
    let p = folder(project).join(UPLOAD_FOLDER).join(LIVE_FILE);
    if !p.is_file() {
        return Err(refuse("make the update files first"));
    }
    let bytes = std::fs::read(&p).at(&p)?;
    let e: Envelope =
        serde_json::from_slice(&bytes).map_err(|_| refuse("make the update files again"))?;
    open_live_file(&bytes, &id, &e.public_key)
}

// ---------------------------------------------------------- the player's side

/// What a player's computer remembers about one game's updates.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct PlayerLive {
    /// Whose game this was; another publisher's starts anew.
    pub publisher_key: String,
    /// The player's answer; none: not asked yet, so nothing is looked up.
    pub allowed: Option<bool>,
    pub checked_at: Option<String>,
    pub file: Option<LiveFile>,
    /// News the player has seen.
    pub read: Vec<String>,
}

/// What the player sees of a game's live updates.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LiveView {
    /// The web site the game looks at.
    pub host: String,
    pub allowed: Option<bool>,
    pub checked_at: Option<String>,
    pub update: Option<UpdateOffer>,
    pub news: Vec<SeenNews>,
    pub checks: Checks,
    /// The look just now switched events or things for sale, so what is on
    /// the screen may be old.
    pub switched: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct UpdateOffer {
    pub version: String,
    pub notes: String,
    pub size: u64,
    /// This Homebrew Player is too old for it.
    pub needs_newer_player: bool,
    /// A match saved on the table would be lost.
    pub unfinished_match: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SeenNews {
    #[serde(flatten)]
    pub item: NewsItem,
    pub unread: bool,
}

/// Whether version `a` comes after `b`; anything unreadable does not.
pub fn is_newer(a: &str, b: &str) -> bool {
    match (semver::Version::parse(a), semver::Version::parse(b)) {
        (Ok(a), Ok(b)) => a > b,
        _ => false,
    }
}

/// Whether this program can play what needs `min` at least.
pub fn can_play(min: &str) -> bool {
    !is_newer(min, APP_VERSION)
}

/// The rules as the game was published, kept beside the installed project
/// while switches change them.
pub(crate) const RULES_FILE: &str = "rules-as-published.json";

/// Bring an installed game's events and shop items to where `switches` says.
/// Returns whether anything changed.
pub(crate) fn switch_rules(
    project: &Project,
    kept: &Path,
    switches: &Switches,
) -> CoreResult<bool> {
    if switches.is_empty() && !kept.exists() {
        return Ok(false);
    }
    let now = crate::setup::get_rules(project.db())?;
    let original: GameRules = if kept.exists() {
        read_json(kept)?
    } else {
        write_json_atomic(kept, &now)?;
        now.clone()
    };
    let mut next = original;
    let decks = crate::decks::list(project.db())?;
    switches.apply(&mut next, |id| {
        decks.iter().find(|d| d.id == id).map(|d| d.name.clone())
    });
    if next == now {
        return Ok(false);
    }
    let data = serde_json::to_string(&next).map_err(|e| CoreError::Other(e.to_string()))?;
    project.db().with_transaction(|tx| {
        tx.execute("UPDATE game_rules SET data = ?1 WHERE id = 1", [&data])?;
        Ok(())
    })?;
    Ok(true)
}
