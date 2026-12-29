# Official plugins

A plugin adds a bigger feature to Homebrew without being part of it. The first
is the **creator assistant** (`plugins/assistant`), which reads what a card
says and suggests its abilities.

| | Addon | Custom effect | Plugin |
| --- | --- | --- | --- |
| Carries | Cards, templates, art, effects | Lua, in the sandbox | A program |
| Made by | Anyone | Anyone | Homebrew's makers only |
| Trusted because | It can't do harm | It can't do harm | Its signature |

The Lua sandbox is untouched: plugins are not a way around it. Homebrew works
fully without any plugin, and the installer contains none.

## What works, and what does not yet

| | State |
| --- | --- |
| Signed packages, installing, updating, going back a version, switching off, removing | Works |
| Downloads a plugin needs: with a progress bar, stopping, going on later, or from a file | Works |
| Running the program beside Homebrew, and starting it again after a crash | Works |
| Reading card text into abilities | Works, with the limits below |
| An official key in Homebrew | **Missing.** `official-keys.json` is empty, so Homebrew installs no plugin yet |
| Plugins in Homebrew Player and inside published games | The manifest and the host allow for it (`runsIn`, `inGames`); no screens and no packing yet |
| Screens drawn by a plugin; internet requests through Homebrew | Not built. `hosts` is only shown to the user |
| Sharing corrected examples to train a small model; the small model | Not built |

## The package

`.cfplugin` is a zip:

```
plugin.json              the manifest, with the sha256 of every other file
plugin.sig               Ed25519 signature of plugin.json, and the public key
README.md, LICENSE.txt
licenses/<file>          licenses of what is built in
data/<file>
bin/<system>/<file>      the program, such as bin/windows-x86_64/…
```

Nothing else may be inside: no other folders, at most 500 files and 1 GB. A
package is refused, and nothing of it kept, when its key is not one of
`crates/cardforge-core/src/plugins/official-keys.json`, the signature is wrong,
a file is missing, added or changed, or a name is not plain.

| Manifest field | Meaning |
| --- | --- |
| `manifestVersion` | 1 |
| `id`, `name`, `version`, `author`, `description` | The id starts with `cardforge.` |
| `minAppVersion`, `hostApi` | What it needs; `hostApi` is a range such as `^1.0` |
| `runsIn`, `inGames` | `studio`, `player`; whether published games may carry it |
| `programs` | System to program |
| `offers` | Features by name, such as `text.toAbilities` |
| `access` | `project.setup`, `project.cards`. Homebrew refuses to send anything not listed |
| `hosts` | Internet hosts it uses, shown before installing |
| `downloads` | Files too big for the package: id, name, size, sha256, https address, license |

Installed plugins live in `%LOCALAPPDATA%\com.cardforge.app\plugins`
(`<CARDFORGE_DATA_ROOT>/plugins` in tests): `state.json`,
`<id>/versions/<version>/` for the current and the previous version, and
`<id>/downloads/`. The files are checked again each time the program starts.

A plugin is a normal program with the user's own rights. What it lists is a
promise its makers signed, not a wall around it.

## Talking to a plugin

Homebrew starts the program when a feature is used first and talks over
standard input and output, one JSON object per line. No port is opened.
Standard error goes to Homebrew's log.

```
→ {"id":1,"method":"hello","params":{"hostApi":"1.0.0","appVersion":"…","downloads":{"model":"<path>"}}}
← {"id":1,"result":{…}}
→ {"id":2,"method":"text.toAbilities","params":{…}}
← {"id":2,"progress":{"stage":"reading"}}
← {"id":2,"result":{…}}      or {"id":2,"error":"words for the user"}
→ {"cancel":2}
```

It must end when its input closes; after two seconds it is ended.

### `text.toAbilities`

In: `text`, `cardName`, `cardType` (its name) and `game`: names and ids of the
card types, elements, resources, keywords and number fields, which field and
resource damage lowers, the zones by role, and the cards the text mentions
(`ui/src/plugins/gameFacts.ts`). Out: `parts`, each with its `text` and either
an `ability`, a `problem`, or `skipped` (flavor text, bare keywords), and
`notes` for the creator. Homebrew checks each ability like one written by hand
(`plugins/card_text.rs`) and adds nothing until the creator ticks it.

## The assistant

It runs Qwen3.5 4B (2.6 GB, Apache 2.0) with llama.cpp on the processor.

1. The text becomes plain words and is cut into sentences (`reading.rs`).
2. The model says for each sentence what it does, in a small fixed vocabulary.
   A grammar lets it write only the numbers, names and choices that sentence
   allows, and "I can't" is always one of them.
3. `build.rs` turns that into abilities. What it knows for certain it does not
   leave to the model: sentences with conditions, choices, counting, searching
   or copying are turned down, dropped "+1 Attack and +1 Health" halves are put
   back, and a number or verb of the text that is missing gives a note.

`check/check.py` compares what it makes with what the texts mean. For version
0.1.0 (4 processor cores, about 9 seconds a card after the first, which takes
about 50):

| Texts | Right |
| --- | --- |
| The demo game's own cards | 64 of 64 |
| The same kind of things in other words | 11 of 12 |
| Texts it must turn down | 8 of 8 |
| New texts it was not adjusted for, at the first try | 9 of 12 |

The first three groups were used while building it, so the last one says most
about other games. (Two of its three misses are fixed since.) Of the wrong
answers left, one is refused with a message and one has a note.

```bash
cd plugins/assistant
cargo test --release
cargo build --release
python3 check/check.py target/release/cardforge-assistant <model.gguf> [--part 1/8] [--only words]
```

Building needs CMake, a C++ compiler and libclang. It is a Cargo workspace of
its own, so Homebrew builds and tests without them.

## Releasing a plugin

1. The **Assistant plugin** workflow builds `assistant-unsigned.cfplugin`.
2. The owner signs it in Homebrew, on the computer that has the official key:
   Settings, Plugins, **Sign…**. The row shows only there.
3. The signed file is what people install.

The official key is the owner's publisher key (`docs/publishing.md`). Its public
half (Publish, "Public key, safe to share") is listed in `official-keys.json`; the private half never leaves the
owner's computer, and never goes into this repository or CI. Whoever has it can
make programs that Homebrew runs, so keep its backup safe. To replace a lost or
leaked key, change the list and release a new Homebrew.

## Trying one without the official key

```bash
cargo run -p cardforge-core --example plugin_package -- sign-test unsigned.cfplugin test.cfplugin <key folder>
CARDFORGE_PLUGIN_KEY=<the key it printed> npm run dev
```

Only development builds read `CARDFORGE_PLUGIN_KEY`.
