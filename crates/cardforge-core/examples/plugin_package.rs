//! Make plugin packages (`docs/plugins.md`).
//!
//! `cargo run -p cardforge-core --example plugin_package -- build <folder> <unsigned.cfplugin>`
//! `cargo run -p cardforge-core --example plugin_package -- sign-test <unsigned.cfplugin> <signed.cfplugin> <key folder>`
//!
//! `sign-test` signs with a throwaway key kept in the key folder and prints
//! its public half. Only development builds of Homebrew started with
//! CARDFORGE_PLUGIN_KEY set to it run the result. Official plugins are signed
//! in Homebrew itself, on the owner's computer.

use cardforge_core::plugins::package;
use cardforge_core::publish::key::KeyStore;
use std::path::Path;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args[..] {
        ["build", folder, out] => {
            let m = package::build(Path::new(folder), Path::new(out))?;
            println!("{} {} (unsigned): {out}", m.id, m.version);
        }
        ["sign-test", file, out, keys] => {
            let store = KeyStore::new(Path::new(keys));
            let key = match store.load()? {
                Some(k) => k,
                None => store.create("Plugin test key")?,
            };
            package::sign(Path::new(file), Path::new(out), &key)?;
            println!("{}", key.public_key());
        }
        _ => return Err("see the top of plugin_package.rs for how to use this".into()),
    }
    Ok(())
}
