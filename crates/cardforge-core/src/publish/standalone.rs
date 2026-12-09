//! Standalone export: a published game packed with CardForge Player into one
//! zip that a player unpacks and runs, with nothing else to install.
//!
//! Layout (one top folder, named after the game):
//!
//! | File | What |
//! |---|---|
//! | `<Game>/<Game>.exe` | CardForge Player, renamed (no `.exe` off Windows) |
//! | `<Game>/<id>-<version>.cfgame` | The signed game, unchanged |
//! | `<Game>/builtin/effects/…` | CardForge's official effects, which the Player runs |
//! | `<Game>/README.txt` | How to start it, and where players' data lives |
//!
//! The Player finds the `.cfgame` next to itself, installs it into its own
//! library (with every signature check) and opens straight into it. Players'
//! decks live in the Player's data folder, not in the unpacked folder, so
//! they survive deleting the folder and unpacking a newer version.

use super::game;
use crate::error::{CoreError, CoreResult, IoContext};
use serde::Serialize;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

/// What [`pack`] wrote.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StandaloneResult {
    pub path: PathBuf,
    /// The program's file name inside the zip, such as `Five Realms.exe`.
    pub program: String,
    pub game_id: String,
    pub version: String,
    /// `windows`, `linux` or `macos`: the system the packed Player runs on.
    pub platform: String,
    pub size: u64,
}

/// The system a Player binary is for, judged by its file name.
pub fn platform_of(player_exe: &Path) -> String {
    let is_exe = player_exe
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("exe"));
    if is_exe {
        "windows".into()
    } else {
        std::env::consts::OS.into()
    }
}

/// A game name made safe as a file and folder name on every system.
pub fn file_name(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.' | '(' | ')' | '\'') {
            out.push(c);
        } else if !out.ends_with(' ') {
            out.push(' ');
        }
    }
    let mut out: String = out
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .trim_matches(|c: char| c == '.' || c == ' ')
        .chars()
        .take(60)
        .collect();
    out = out.trim_end_matches(['.', ' ']).to_string();
    const RESERVED: &[&str] = &[
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
        "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    ];
    if out.is_empty() {
        out = "Game".into();
    }
    if RESERVED.iter().any(|r| r.eq_ignore_ascii_case(&out)) {
        out.push_str(" game");
    }
    out
}

/// The zip's suggested name: `<Game>-<version>-<platform>.zip`.
pub fn default_zip_name(game_name: &str, version: &str, player_exe: &Path) -> String {
    format!(
        "{}-{}-{}.zip",
        file_name(game_name).replace(' ', ""),
        version,
        platform_of(player_exe)
    )
}

fn zip_err(e: zip::result::ZipError) -> CoreError {
    CoreError::Validation(format!("could not write the zip: {e}"))
}

/// Pack `game_file` (checked first, like the Player will) with the Player
/// binary and the official effects into `dest` (a `.zip`). Writes to a
/// temporary file and renames it into place, so a failure leaves no
/// half-written zip.
pub fn pack(
    game_file: &Path,
    player_exe: &Path,
    official_effects: &Path,
    dest: &Path,
) -> CoreResult<StandaloneResult> {
    let g = game::read(game_file)?;
    if !player_exe.is_file() {
        return Err(CoreError::Validation(format!(
            "CardForge Player was not found at {}; reinstall CardForge to get it back",
            player_exe.display()
        )));
    }
    if !official_effects.is_dir() {
        return Err(CoreError::Validation(format!(
            "CardForge's official effects were not found at {}",
            official_effects.display()
        )));
    }
    let platform = platform_of(player_exe);
    let folder = file_name(&g.manifest.name);
    let program = if platform == "windows" {
        format!("{folder}.exe")
    } else {
        folder.clone()
    };
    let game_name = format!("{}-{}.cfgame", g.manifest.id, g.manifest.version);

    if let Some(p) = dest.parent() {
        fs::create_dir_all(p).at(p)?;
    }
    let partial = dest.with_extension("partial");
    let result = (|| -> CoreResult<()> {
        let file = fs::File::create(&partial).at(&partial)?;
        let mut zip = zip::ZipWriter::new(file);
        let deflate = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        let program_opts = deflate.unix_permissions(0o755);
        let stored = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Stored);

        zip.add_directory(format!("{folder}/"), deflate)
            .map_err(zip_err)?;
        zip.start_file(format!("{folder}/{program}"), program_opts)
            .map_err(zip_err)?;
        let mut exe = fs::File::open(player_exe).at(player_exe)?;
        std::io::copy(&mut exe, &mut zip).at(player_exe)?;

        // Already compressed: store it as it is.
        zip.start_file(format!("{folder}/{game_name}"), stored)
            .map_err(zip_err)?;
        let bytes = fs::read(game_file).at(game_file)?;
        zip.write_all(&bytes).at(game_file)?;

        zip.add_directory(format!("{folder}/builtin/"), deflate)
            .map_err(zip_err)?;
        add_dir(
            &mut zip,
            official_effects,
            &format!("{folder}/builtin/effects"),
            deflate,
        )?;

        zip.start_file(format!("{folder}/README.txt"), deflate)
            .map_err(zip_err)?;
        zip.write_all(readme(&g.manifest, &program).as_bytes())
            .at(&partial)?;
        zip.finish().map_err(zip_err)?;
        Ok(())
    })();
    if let Err(e) = result {
        let _ = fs::remove_file(&partial);
        return Err(e);
    }
    fs::rename(&partial, dest).at(dest)?;
    let size = fs::metadata(dest).at(dest)?.len();
    Ok(StandaloneResult {
        path: dest.to_path_buf(),
        program,
        game_id: g.manifest.id,
        version: g.manifest.version,
        platform,
        size,
    })
}

fn add_dir<W: Write + std::io::Seek>(
    zip: &mut zip::ZipWriter<W>,
    dir: &Path,
    prefix: &str,
    opts: zip::write::SimpleFileOptions,
) -> CoreResult<()> {
    zip.add_directory(format!("{prefix}/"), opts)
        .map_err(zip_err)?;
    let mut entries: Vec<_> = fs::read_dir(dir)
        .at(dir)?
        .collect::<Result<Vec<_>, _>>()
        .at(dir)?;
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let path = e.path();
        let ft = e.file_type().at(&path)?;
        if ft.is_symlink() {
            continue;
        }
        let name = format!("{prefix}/{}", e.file_name().to_string_lossy());
        if ft.is_dir() {
            add_dir(zip, &path, &name, opts)?;
        } else {
            zip.start_file(name, opts).map_err(zip_err)?;
            let mut f = fs::File::open(&path).at(&path)?;
            std::io::copy(&mut f, zip).at(&path)?;
        }
    }
    Ok(())
}

fn readme(m: &game::GameManifest, program: &str) -> String {
    let mut s = format!("{} {}\r\n", m.name, m.version);
    if !m.publisher.name.is_empty() {
        s.push_str(&format!("by {}\r\n", m.publisher.name));
    }
    if !m.description.is_empty() {
        s.push_str(&format!("\r\n{}\r\n", m.description.replace('\n', "\r\n")));
    }
    s.push_str(&format!(
        "\r\nTo play, run {program}. No internet connection or installation is needed.\r\n\
         \r\n\
         Your decks are kept in CardForge Player's own data folder, not in this\r\n\
         folder, so you can delete this folder and unpack a newer version without\r\n\
         losing them. A newer version is accepted only when it is signed by the\r\n\
         same publisher.\r\n\
         \r\n\
         Made with CardForge.\r\n"
    ));
    s
}
