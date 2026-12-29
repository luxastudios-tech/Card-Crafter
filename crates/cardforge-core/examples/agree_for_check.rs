//! Writes the "I agree" of an automated check into its own Player profile,
//! where no person can click. Used by `scripts/windows-standalone-check.ps1`
//! after it has seen that the game stays closed without it.
//!
//! `cargo run -p cardforge-core --example agree_for_check -- <profile data folder> <game.cfgame>`

use cardforge_core::agreements::AgreementLog;
use cardforge_core::publish::game::read_manifest;
use cardforge_core::terms::Terms;
use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [data, game] = args.as_slice() else {
        return Err("usage: agree_for_check <profile data folder> <game.cfgame>".into());
    };
    let log = AgreementLog::new(Path::new(data));
    let of_game = Terms::of_game(&read_manifest(Path::new(game))?);
    for t in [Some(Terms::player()), of_game].into_iter().flatten() {
        let a = log.agree(&t, &t.text_sha256(), env!("CARGO_PKG_VERSION"))?;
        println!("agreed to {} version {}", a.document, a.version);
    }
    Ok(())
}
