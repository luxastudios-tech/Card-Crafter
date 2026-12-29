# Purchases (selling for real money)

A creator can put a real price on anything in a shop. Players pay on a page of
the creator's own and get a code; the code unlocks what they bought. The
creator's steps are in the [user guide](user-guide.md#selling-for-real-money);
this page is how it works.

The money never comes near Homebrew: there is no Homebrew account, server or
share of a sale. Creators are the sellers, and carry the responsibility
([terms.md](terms.md#selling)).

## The parts

| Part | Where |
| --- | --- |
| Prices, products, receipts, giving and taking back goods | `crates/cardforge-core/src/purchases.rs` (never goes online) |
| The purchases addon, an [official plugin](plugins.md): the only program that talks to a store | `plugins/purchases/src` |
| The receipt service each creator runs, a Cloudflare Worker with a D1 database | `plugins/purchases/service/worker.js`, built into the addon |
| The creator's screen | `crates/cardforge-app/src/sales_commands.rs`, `ui/src/routes/Sales.tsx`, `ui/src/sales/` |
| Buying in the game | `crates/cardforge-player/src/purchases.rs`, `ui/src/sales/PaidSteps.tsx` |

Without the addon, Homebrew still opens and saves games with real prices; it
can't set up a store, make codes or publish them.

## What can be sold

Everything a shop can hold: cards, decks, looks, titles, currency, card packs,
[Unlock Packs](events.md#unlock-packs) and bundles. Homebrew blocks nothing. The
Sales page only notes when something depends on chance, or is currency that can
buy such things, because some countries and payment services limit that.

A shop item has `paid: { amount, currency, page? }`, the amount in the smallest
unit (499 is $4.99). The price is what players are shown; the creator's page
decides what they pay. A product's id is `<shop id>/<item id>`, so codes keep
working when its name, price or content changes, and stop having something to
give when the item is deleted.

## The store

**Set up my store** asks for a Cloudflare API token and does the rest: it finds
the account, creates a D1 database, uploads the service with its two secrets,
gives it an address on `workers.dev` and checks that it answers. The token is used
once and kept nowhere.

| Kept | Where |
| --- | --- |
| Address, public key, page where codes are sold | `<project>/sales.json`, and the signed manifest of the published game (`store`) |
| The key that signs receipts, and the secret that lets Homebrew make codes | `<app config folder>/stores/<project id>.json`, and in the Cloudflare account. Never in the project, which people share |
| Codes (as SHA-256 fingerprints, with the last four letters), notes, which computers used them | The creator's D1 database |

**Save a backup…** writes both halves to a file. Without the keys no new codes
can be made for games already out, so the page asks for it.

The service answers `POST` at `/v1/redeem` and `/v1/status` for games, and
`/v1/admin/check`, `codes`, `list`, `cancel` and `free` for the creator. Its
answers to games are signed with Ed25519 over the exact text.

## Codes and receipts

A code is `HB.` and 16 characters, 80 random bits, so guessing one is hopeless.
The box for [bonus codes](events.md#bonus-codes) takes them too; `HB.` tells them
apart, and a bonus code can't begin with it.

The button to the creator's page is refused when the player already has
everything in the item, so nobody pays for nothing.

1. The game sends the code, the game's id and a random name for this computer,
   another one in every game.
2. The service counts the computer and answers with a receipt: game, sale, item,
   computer, time, signature.
3. The game checks the receipt against the key in its signed manifest and gives
   the goods. Receipts are in `purchases/<game id>.json`, in one step with the
   collection, so neither is saved without the other.

The same code on the same computer gives lasting things again if they are
missing, never currency, packs or cards twice. A code works on one computer
unless the creator allows more when making it.

## Refunds

**Cancel** on the Sales page stops the code. A game with purchases asks its store
once a day whether one was cancelled, sending only the sale numbers, and then
takes the goods back: looks, titles, decks, cards, unopened packs, and as much of
the currency as is left. Without internet, or when the store is gone, everything
stays.

## In published games

A game that sells something carries the signed addon as
`plugins/purchases.cfplugin`, for Windows alone about 1 MB, so players install
nothing. Homebrew Player checks its signature like that of any plugin, and
starts it only when a code is entered or a purchase is looked after.

Publishing stops when something has a real price and there is no store.

## What it does not do

- Everything is inside the game's file, paid things too. A person who takes the
  file apart can look at them, and one who edits their own save can have them.
  The receipts protect a creator's sales from ordinary sharing, not from that.
- There is no checkout in the game, and no list of payments: that is on the
  creator's page.
- A cancelled sale can't be brought back; make a new code. What came out of a
  pack that was already opened stays with the player.
- A store can only be set up on Cloudflare.

## Releasing and testing

The **Purchases plugin** workflow tests the service and the addon and builds
`purchases-unsigned.cfplugin`. The owner signs it as described in
[plugins.md](plugins.md#releasing-a-plugin).

```bash
cd plugins/purchases && cargo build
cd service && npm ci && npm test
```

`standin.js` plays Cloudflare on this computer, with the real service running in
Miniflare. The addon's tests and `e2e/specs/purchases.e2e.js` and
`e2e/specs/player/purchases.e2e.js` use it: set up, make codes, publish, buy,
refund. Debug builds of the addon take `CARDFORGE_CLOUDFLARE_API` and
`CARDFORGE_CLOUDFLARE_STORE` for that; release builds ignore them. The requests
follow Cloudflare's documentation, but no test uses a real Cloudflare account.
