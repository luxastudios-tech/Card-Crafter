# Card sets

A set is a group of cards a creator releases together ("Set 1", "Grave
Tide"), with its own symbol. Sets are the tenth setup kind (`cardSet`, table
`card_sets`), so they travel with rule set files, addons and published games
like rarities do.

```jsonc
// CardSetData
{ "code": "GT",                 // up to 8 characters, shown when there is no symbol
  "color": "#862e9c",           // the code's color, and the set's color in lists
  "iconAssetId": "<asset id>",  // the set symbol
  "description": "" }
```

## Putting cards in a set

A card joins a set through a **Set** field (field kind `cardSet`, one set id)
on its card type, like rarity. The Sets tab in Game setup offers a button that
adds a Set field to every card type that has none. The card editor shows a
picker; the card library and the pack contents list filter by set
(`CardQuery.setIds`). Text templates can show the set's name with `{set}`
(the field key).

## Set symbol on cards

The template designer's **Set symbol** component draws the card's set icon
(from `field`, or the first set field). With a fill, the icon's silhouette is
filled with that paint, for example "Rarity color" (the default for a new
component), so a skull icon becomes a solid red skull on a red-rarity card.
With no fill the icon is drawn as uploaded. A set without an icon shows its
code. Cards keep the template version they were drawn with, so adding the
component to a template reaches existing cards through the usual template
update.

## Packs per set

A card pack with `setId` draws from every live card of that set instead of
its own `cards` list, so cards added to the set later come out of the pack too
(`packs::pool_ids`, mirrored by `packOdds` in the UI). Rarity weights,
duplicates and everything else work the same. A set used by a pack or a card
cannot be deleted.

## The word "Set"

`rules.terms.cardSet` is the game's own word (default "Set"), edited under
Game setup, Rules, Your game's words. The Sets tab, the filters and the pack
editor use it.

## Tests

`crates/cardforge-core/tests/card_sets.rs`: validation and the game term, a
pack drawing from its set as cards move in and out, delete protection, the
card filter, and a published game opening a set's pack.
