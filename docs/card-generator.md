# Card generator

The card generator (**Cards → Generate cards…**, route `/cards/generate`) makes a batch of cards from rules the creator sets, called a **recipe**. Cards are made without pictures. The generator only ever creates ordinary cards: once made, they are edited, filtered, built into decks and played like any other card.

The design that was reviewed and approved is the "Card Generator feature design" document; the owner's decisions on its open questions are recorded in [decisions.md](decisions.md).

## Recipe

A recipe is one JSON document (`setup::generator::Recipe`). Every part is optional and has a default taken from the project (`generator_default_recipe`).

| Part | What it sets |
| --- | --- |
| Basics | How many cards (1 to 500), which card types and how many of each (weights), which card set |
| Elements | Element weights, how many cards are hybrid, which pairs are allowed, colorless share |
| Keywords | Which keywords, their weight, how many per card, values for keywords with a number |
| Abilities | Simple ability patterns (see below) and custom abilities with a point price |
| Stats and cost | Cost range and curve shape (flat, low, middle, high or custom), cost resource, and each number field as a strength, a drawback or a fixed value, with min and max |
| Power and rarity | The power slider (-3 to +3, applied to stats, cost or both), base and per-cost budget, variety, hybrid bonus, rarity spread with a bonus per rarity, and whether to calibrate from the project's own cards |
| Names and tags | Editable word lists (first words by element, last words by card type, endings by element) or numbered names, whether to mix name shapes, and a tag to add |
| Variety (Basics tab) | Four switches, all on by default: roles, mixed triggers, mixed targets and avoiding repeats (see [Variety](#variety)) |

Counts are exact: types, rarities, costs and hybrid shares are split with the largest-remainder method, so 20 cards at 60/30/10 are always 12, 6 and 2.

## How a card is made

1. **Plan.** Each card slot gets its type, rarity, cost, elements and whether it needs a custom ability (rarer slots first).
2. **Budget.** `(base + perCost × cost) × (1 + rarity bonus) × slider × variety`, plus the hybrid bonus for each extra element. A slot that needs a custom ability reserves that ability's points.
3. **Spend.** Abilities first, then keywords, then strength stats by their lean weights; drawback stats give points back. Cards with no number fields (spells) take larger ability amounts and may get up to three abilities.
4. **Check.** A card more than 15% over or under its budget is flagged in the preview.

With **calibrate** on and at least 8 non-generated cards in the project, base and per-cost come from a straight-line fit of those cards' stat totals against their cost, so generated cards match the creator's own power level.

The same recipe and seed always give the same cards.

## Variety

Four switches on the Basics tab (`variety` in the recipe) keep a batch from feeling like one card with small changes. They change what a card spends its points on, never how many points it has.

- **Roles** (`roles`). Each card with strength stats gets a role, as exact counts over the batch: balanced, aggressive, defender, utility, value and finisher (shares 2 : 2 : 2 : 1.5 : 1.5 : 1). Finishers go to the most expensive cards. Aggressive cards put most stat points in the stat buffs raise (Attack), defenders in the stat damage lowers (Health), balanced cards keep their stats even, and finishers lean to Attack. Utility and value cards take at least one ability when the recipe allows one; aggressive cards and defenders take as few as allowed and spend the rest on stats. Roles also favor fitting patterns (aggressive: damage and buffs; defender: healing; utility: draw, discard and destroy; value: draw, gain and death damage) and, going by the keyword's name, fitting keywords (an aggressive card favors names like Trample or Swift, a defender names like Guard or Hexproof). The preview shows each card's role as a badge.
- **Mixed triggers** (`triggers`). On cards that stay in play, damage, heal, draw, discard, gain and buff abilities may happen when the card attacks (only for card types with an attack ability), at the start of your turn, once per turn on demand, whenever a card of the targeted type enters play under your control, or when the card is destroyed, as well as when it is played. Abilities that can happen again cost more: attacks ×1.25, start of turn ×1.6, once per turn ×1.35, enters play ×1.25; when destroyed ×0.8.
- **Mixed targets** (`targets`). Damage to cards may hit one enemy card, each enemy card (×2 points) or any card (×0.9). Buffs may go to all your other cards this turn, one of your cards for good, or the card itself for good (×0.8).
- **Avoid repeats** (`spread`). A pattern, trigger, pattern with trigger, or keyword the batch already used is picked less often each time it is used.

With **Mix name shapes** (`names.patterns`, on by default) names come as "Ember Hound", "Hound of Cinders" (an ending starting with "of"), "Ember Hound, the Kindler" (an ending starting with "the") or, for the rarest rarity when the recipe has three or more, "The Ember Hound". Endings come from the **Endings, by element** lists (`names.epithets`); the starter recipe fills them for elements with common names and adds an "any element" list.

## Simple abilities

Simple abilities are real structured abilities, built from the built-in effects, so they play in matches with no extra work.

| Pattern | Effect | Points |
| --- | --- | --- |
| damage | Deal N damage to a card or a player | 1.75 per point |
| heal | Restore N | 1 per point |
| draw | Draw N cards | 2.5 per card |
| discard | Opponent discards N | 3 per card |
| buff | Give a card +N | 1 per point |
| gain | Gain N of a resource | 0.75 per point |
| destroy | Destroy a card | 1.5 + 1 per extra |
| sacrificeDraw | Sacrifice a card, draw N | 2.5N − 1.5 |
| sacrificeCost | Sacrifice a card as an extra cost | 1.75N − 2 (gives points back) |
| deathDamage | When this dies, deal N damage | 1.4 per point |
| custom | A whole ability the creator builds, or copies from a card ("Copy ability from…"), with its own points | as set |

Which zone, card type, field and resource these patterns use is in the recipe's **ability targets**, guessed from the project's names and changeable.

## Preview and create

The preview shows every card drawn with its template, with its point lines. A card can be locked, rerolled (same slot, new seed) or removed. **Create** writes all cards in one transaction; names that clash with existing cards get a roman numeral suffix.

## Generated notes

Each created card keeps notes in the nullable `cards.generated` column (JSON, `GeneratedNotes`): batch id, recipe name, seed, budget, points spent, point lines, the abilities it was given, whether it needs a custom ability, and a fingerprint of the card as created. The notes are only shown to the creator, folded away on the card editor's **Card configuration** tab. They are never part of published games.

- **Needs ability:** cards tagged as needing a custom ability appear under the library's **Needs ability** filter until the card has more abilities than the generator gave it, or the creator clicks **Clear the tag**.
- **Batches:** the library can filter by batch, and the generator lists batches with how many cards were edited since (fingerprint changed). **Undo** moves a batch's unedited cards to the trash; edited cards are only moved when the creator also ticks "Also move edited".

## Saved recipes

Recipes are saved in the project (`generator_recipes` table) and are not part of published games. A recipe can also be exported on its own as a `.cfrecipe` file (`format: "cardforge.recipe"`, version 1). The file names every element, card type, keyword, rarity and resource it uses, so importing into another project maps them by kind and name; anything missing is listed and left out.

## Tests

`crates/cardforge-core/tests/generator.rs` covers seeds, exact shares, hybrids, the slider, rarity and calibration, keywords, simple and copied abilities, notes, filters and undo, name clashes, rerolls, variety (roles spread over the batch, more than one trigger, aggressive cards leaning to Attack, name endings, and the switches turned off), recipe save/export/import, refused recipes and 500-card previews. `ui/src/generator.test.tsx` covers the screen.
