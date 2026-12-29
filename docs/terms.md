# Terms and agreements

Three texts, each between the people it is about:

| Text | Between | Asked |
|---|---|---|
| `TERMS.txt` | LUXA Studios and whoever uses Homebrew | Before the studio shows anything; also on the Windows installer's license page |
| `PLAYER-TERMS.txt` | LUXA Studios and whoever uses Homebrew Player | Before the Player shows or installs anything, also in a standalone game |
| The creator's own | The creator of a game and its players | Before the game opens |

A silent install skips the installer's page, so the first launch is the one
that counts. A game a creator tries out with **Try as a player** asks for
nothing.

## Asking

`ui/src/terms/Consent.tsx` draws the page for all three. The boxes start
unticked and can be ticked once the text was scrolled to its end. **I agree**
needs every box. The words beside the boxes come from the core with the text
(`crates/cardforge-core/src/terms.rs`), so the record holds exactly what was
on the screen.

The screens are not the only guard: Homebrew Player's `open_game` and
`install_game_file` commands refuse without the agreements.

The age box makes the person who ticks it say that they are an adult, for
themselves or as the parent or guardian of the user. A minor can cancel most
agreements in Kansas (K.S.A. 38-102), except after claiming to be of age when
the other side had good reason to believe it (K.S.A. 38-103). So the box is a
plain statement without an "or". Homebrew does not check ages. The terms
allow only adults to sell; the purchases addon has to ask for that when it is
built.

## The record

`crates/cardforge-core/src/agreements.rs` keeps every "I agree" in the app's
data folder:

```text
agreements/agreements.json     the signed list
agreements/key.json            the key made on this computer that signs it
agreements/texts/<sha256>.txt  each text that was agreed to
```

An entry has its number, the document, version and SHA-256 of the text, the
words of the ticked boxes, the time, the app version, for a game the
publisher's key, and the hash of the entry before. Each entry is signed
(Ed25519), and so is the end of the list. An entry that was changed, added,
moved, exchanged or removed makes the whole record invalid: the files are
renamed to `*.changed-<stamp>.json` and the person is asked again.

This shows edits; it cannot prevent them. The key is on the same computer, so
someone who takes the program apart could write a new record, and anyone can
delete the folder and be asked again. The time is the computer's clock.
Nothing is sent to LUXA Studios or the creator. A record that nobody can
touch would need a server that keeps a copy.

`terms.json` from version 1 of the terms is left where it is and no longer read.

## Selling

Who wants to sell for real money agrees to `SELLING-TERMS.txt` first, on the
Sales page: they are 18 or older, they are the seller, and what they sell is
their responsibility. It is recorded like the other agreements, and asked again
when the text changes.

## The creator's terms

**Player terms** (under Publish) edits `<project>/player-terms.json`. The
sample is `crates/cardforge-core/src/publish/player_terms_sample.txt`.
Publishing is blocked while there is no text or a `[YOUR ...]` part of the
sample is still in it. The text goes into the signed `game.json` as `terms`,
at most 60,000 characters.

Players are asked again when the text changes, not with every version of the
game. Games published before this have no terms and open without asking.

## Changing our texts

Edit the text, raise its version line and its version in `terms.rs`, and
update the hash in `crates/cardforge-core/tests/terms.rs`, which fails until
all of them agree. Everyone is then asked again. Keep the text plain ASCII,
with each paragraph on one line. The last box names sections by number, and a
test checks that they are still the right ones.
