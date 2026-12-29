# Homebrew user guide

This guide walks through making a trading card game in Homebrew from an empty project to a game your friends can play. It is written for game creators, not programmers. Every step uses Homebrew's visual editors; Lua scripting is optional and has its own guide, [Writing custom effects in Lua](lua-guide.md).

The other files in `docs/` describe how each part works in technical detail. This guide links to them where you might want more.

## Contents

1. [How Homebrew thinks about a game](#1-how-cardforge-thinks-about-a-game)
2. [Projects](#2-projects)
3. [Game setup: the building blocks](#3-game-setup-the-building-blocks)
4. [Elements](#4-elements)
5. [Resources](#5-resources)
6. [Card types and their fields](#6-card-types-and-their-fields)
7. [Rarities and keywords](#7-rarities-and-keywords)
8. [Summoning requirements](#8-summoning-requirements)
9. [Game rules](#9-game-rules)
10. [Templates: how cards look](#10-templates-how-cards-look)
11. [Making cards](#11-making-cards)
12. [Abilities and effects](#12-abilities-and-effects)
13. [Decks and the Deck Builder](#13-decks-and-the-deck-builder)
14. [Testing on the test bench](#14-testing-on-the-test-bench)
15. [The table designer](#15-the-table-designer)
16. [Playing in Game Studio](#16-playing-in-game-studio)
17. [Addons: sharing parts of a game](#17-addons-sharing-parts-of-a-game)
18. [Publishing a finished game](#18-publishing-a-finished-game)
19. [Homebrew Player](#19-cardforge-player)
20. [Where your files live](#20-where-your-files-live)
21. [A checklist for a new game](#21-a-checklist-for-a-new-game)

---

## 1. How Homebrew thinks about a game

Homebrew knows nothing about any particular card game. It does not assume mana, creatures, attacking, or even turns with phases. Everything a game has, you define:

| You define | Examples |
| --- | --- |
| **Elements** | Fire, Water, Shadow; or Clubs and Spades; or none at all |
| **Resources** | Energy, Gold, Health, Action points |
| **Card types** | Unit, Spell, Equipment, Location, Hero |
| **Fields** on each card type | Attack, Health, Cost, Rules text, Artwork |
| **Keywords** | Swift, Guard, Rally 2 |
| **Rules** | Zones, turn phases, hand size, how a player wins, deck limits |
| **Templates** | What each card type looks like |
| **Abilities** | "When this card is played, deal 3 damage to an enemy Unit" |

You build these in roughly that order, because each layer uses the one before it: cards need card types, card types need fields and templates, abilities name elements and zones, and so on. You can go back and change anything later. Homebrew refuses changes that would break something (for example deleting an element that cards still use) and tells you what uses it.

The sidebar follows the same order: **Game setup**, **Cards**, **Templates**, **Effects**, **Card packs**, **Deck Builder**, **Addons**, **Test bench**, **Pack test**, **Sealed & draft test**, **Game Studio**, **Publish**.

**Getting started guide.** The first time you open Homebrew, Home offers a short guide that builds a tiny game with you: a resource, a card type, rules, a template, a few cards, two decks and a test match. It sits in the bottom-right corner while you work, ticks each step off when it sees you have done it, and can be folded into a small button (**–**) or closed at any step (**×** or **Skip the guide**). Choose **No thanks** if you don't want it. You can start it again, or resume where you left off, from Home or **Settings > Getting started guide**.

**Quick open.** Press **Ctrl+K** anywhere (or click **Quick open** at the top of the sidebar) and type a few letters of a name to go straight to a card, deck, template, screen or anything in Game setup. Words can also say what it is ("fire deck"), and first letters work ("es" finds Ember Scout). The arrow keys choose, **Enter** opens and **Esc** closes.

**Help.** Press **F1** (or click **Help** at the bottom of the sidebar) to read this guide beside your work. It opens at the part about the screen you are on, follows you as you move, and has a search. It works without internet.

**Tip: start from the demo.** A new project can include demo content: a small complete game with five elements, three card types, keywords, rules, sample cards and five ready decks. It is the fastest way to see how the pieces fit. Every demo item can be edited or removed, and editing one makes it yours. The first time you open Homebrew, a whole demo game called **Shattered Realms** is already waiting under Recent projects.

---

## 2. Projects

Each game is a **project**: a folder of its own with a database, its artwork and its custom effects. Projects never share data, and making a game never changes Homebrew itself.

### Creating a project

1. Open **Projects** and click **New project**.
2. Give it a name and an optional description.
3. Pick a [starter kit](#starter-kits) under **Start from a small working game**, or tick **Include demo content** if you want the example game to learn from, or do neither to start empty. With the demo content and some kits, **Set up a whole game around it** adds a front end, packs, a shop and more ([the ready-made game](#the-ready-made-game)).
4. Click **Create project**.

Every new game starts with finished screens: a home page, a play menu, decks and a match table, in a [style](#designing-what-players-see-front-end) that goes with its elements. **Preview as player** on the **Front End** page shows them.

You can also start from a game someone shared as an addon: **New project**, then **Start from an addon…** (see [Addons](#17-addons-sharing-parts-of-a-game)).

### The ready-made game

Homebrew can set up everything around the matches for you, from the cards and decks your game has:

- **Front end**: a home screen, a play menu, a menu bar and a look.
- **Card packs**: a booster, a premium pack and one that only campaigns give. Players begin with your first two decks and unlock the other cards.
- **Shop**: tabs for packs, cards, decks and looks, with daily deals and a bundle.
- **Rewards**: achievements, daily and weekly quests, sleeves, deck boxes and playmats.
- **Campaign**: a map with fights, a fork in the road, a market, a hidden stop and a final boss.
- **Runs and tournaments**: five fights in a row with a deck that grows, and a cup for eight players.
- **Events and gifts**: a fair that comes back every winter, daily gifts and a path of prizes.

The demo game comes with all of it. For any other game, open **Current project**, tick the parts you want under **Ready-made parts** and click **Add all of them**. Only parts your game doesn't have are listed, so nothing you made is replaced, and a backup is saved first. A game from an older Homebrew is offered them once; **No thanks** ends the offer, and the parts stay on that page. If your game already has a front end, add a button for each new part yourself.

Everything added is an ordinary part of your game, to change or delete on its own page.

**When you delete decks, cards or the demo content**, the campaign, runs, shop and front end stay and keep a place for what is gone. **Current project** then lists these places. **Fill with my decks and cards** puts your own there, or click a place to choose one yourself. Adding the demo decks again fills their old places too. Fill the campaign's fights before you publish: a fight needs a deck.

### Starter kits

A starter kit is a small finished game you can play right away and then make your own. Choosing one shows how it is played. Each brings its rules, cards, ready decks and computer opponents:

- **Duel**: two players with 20 Life send Units at each other and block. Mana grows by one each round.
- **Lane battler**: three lanes, and every Unit fights straight ahead, so where you play a card matters.
- **Deck-building race**: everyone starts with the same ten cards and buys better ones from a shared market. The first to 15 Points wins.
- **Boss battle**: you against the Stone Giant, a computer boss with its own deck and two phases. Up to three players can fight it together.
- **Cooperative**: two players keep a lighthouse against the Drowned King. They share one Life, have their turn together, and play cards that help each other.

To play, open **Game Studio**, pick two of the decks and give the second player a computer opponent. In the boss battle, choose The Stone Giant, and in the cooperative game The Drowned King; each always brings its own deck.

Everything a kit adds is an ordinary part of your project. Nothing in it is locked or marked as an example, and later versions of Homebrew never change it.

### Working with projects

On the **Projects** screen, **Duplicate** makes a full copy of a project with a new identity. Use it before a risky experiment.

**Current project** in the sidebar shows the open project's details and its tools:

- **Export…** writes a `.cfproj` file: the whole project in one file, including cards and decks, for moving to another computer or keeping as an archive. **Import .cfproj…** on the Projects screen opens one.
- **Back up now** saves a copy inside the project's `backups` folder. Homebrew also backs up automatically each time a project is opened (you can change how many it keeps in **Settings**). **Restore…** puts a backup back, and first saves the current state so a restore can be undone.
- **Assets** holds the project's images and fonts. Every image picker in Homebrew also has **Upload image…** at the top, so you rarely need to come here first. **Check files** finds artwork that went missing from the folder.
- **Close project**.

### Undo and redo

**Undo** and **Redo** in the sidebar take back what was saved in the project, one action at a time, and do it again. Each button names its action, such as "Save card: Ember Scout" or "Move to trash: 12 cards". **Ctrl+Z** and **Ctrl+Y** do the same.

- It covers cards (saving, copying, bulk edits, find and replace, imports, generated cards, the table view, artwork, notes and status, the trash), decks, templates and everything in Game setup, including the front end, table and rulebook. A large import or edit is one step.
- The last 100 actions are kept, until the project closes. Doing something new after an undo forgets what was undone.
- Not covered: emptying the trash, deleting a picture or another file, installing, updating or removing addons and the sample game, publishing, set plans, checkpoints and settings. When one of these changes something for good, earlier actions on the same things leave the list too.
- In a text box Ctrl+Z undoes your typing as usual. The template, table and front end designers, Campaigns, the test bench and Game Studio have their own undo instead; what you saved there is on the list again on any other screen. While a screen has changes you have not saved, the keys do nothing and the buttons ask first, because the screen is loaded again.
- If something else needs what would be taken back, or it was changed in another way since, Homebrew says so, changes nothing and goes on with the action before.

### Working in two windows

**New window** in the sidebar opens the screen you are on in a second window, so you can keep a card open in one and the test bench in the other. Ctrl+click (or a click with the middle mouse button) on any link does the same for that link. Up to eight extra windows can be open.

All windows share the open project. When you save something in one, the card list and other lists in the others follow by themselves. A screen you may be working in, such as the card editor, says **The project changed in another window** and waits for you to load it again, so nothing you typed is lost. A match on the test bench keeps going; restart it to play with the changes. The test bench, Game Studio and the sealed and draft test can each be in one window at a time, because there is one match: **Use it here** moves it.

Closing an extra window changes nothing else. Closing the main window, or opening another project, closes the extra ones too, so save there first.

### The dashboard

**Dashboard** in the sidebar shows how the open game is coming along:

- **Progress**: how many cards are in each column of the status board, how full each set plan is, and the to-dos left in your card notes.
- **Needs attention**: cards that no longer fit the game setup, decks that break a rule and artwork files that are missing from the folder, each with the reason and a link.
- **Missing art**: the cards whose artwork field is still empty.
- **Balance**: how many cards each element has at each cost, with darker squares for more cards, so gaps stand out. Costs, elements and card types are also charted one by one.
- **Recent work**: the cards, decks, templates and setup items you changed last.

Pick a set at the top to look at that set alone. **Count demo cards** decides if the example cards take part; it starts off as soon as you have cards of your own. The dashboard only shows things, it never changes any.

### Artist credits

**Artist credits** (in the Assets panel) writes down who made each picture, sound or font, where it came from and its license. Tick one file or many, fill in the parts you know and click **Save credit**; parts you leave alone keep each file's own value. **Without an artist** lists what is still missing. A template can print the artist on the card, and your published game gets a Credits page (see [Homebrew Player](#19-homebrew-player)).

Only one Homebrew window can have a project open at a time. Renaming a project changes its display name, not its folder; a project is identified by an id inside it, so moving or renaming the folder is safe.

More detail: [project-format.md](project-format.md), [assets.md](assets.md).

---

## 3. Game setup: the building blocks

**Game setup** has a tab for each kind of building block: Card types, Elements, Resources, Keywords, Summoning requirements, Rarities and Rules. Each tab lists its items; click one to edit it, or **New** to add one.

Things to know before you start:

- **References are checked.** If a card type names a zone that does not exist, the save is refused and the message says why. If you try to delete an element that cards use, Homebrew lists the cards instead. A small check at the top of the screen reports any problems in the setup.
- **Demo content** can be added to an existing project with **Add demo content**, and removed with **Remove demo content**. Removing only deletes demo items your own content does not use, and tells you what it kept. A front end, packs, shop, campaign and rewards stay, ready for your own cards ([the ready-made game](#the-ready-made-game)).
- **Newer demo content.** When a Homebrew release comes with newer demo content, Game setup offers **Update demo content…** for projects that have the demo. It is optional: choose **Not now** to hide the note. The update shows what will change before anything does, and only updates demo items you haven't edited; anything you changed or deleted is left as it is.
- **Rule sets.** **Export rule set** saves all of the setup (not the cards) to a file, and **Import rule set** brings one into another project. This is a one-time copy. If you want something you can update later, use an [addon](#17-addons-sharing-parts-of-a-game) instead.

More detail: [game-setup.md](game-setup.md).

---

## 4. Elements

Elements are the "colors" or "factions" of your game. A game can have none, two, or twenty.

Each element has:

- a **name**, **description** and **color** (templates can paint a card in its element's color);
- an **icon** (upload a PNG with a transparent background, or an SVG);
- **interactions** with other elements: a label per other element, such as "strong", "weak" or "immune", or any word you choose up to 24 characters. Labels do nothing by themselves. Abilities can test them ("if Fire is *strong* against that card, deal 1 more damage").
- an optional **element pool** setup: a starting amount, a maximum, and a phase when the active player's pool empties. Pools are how a game pays element costs, like mana from lands. If your game pays an element with a resource instead, choose that resource under **Pay with**. Players also have a **Colorless** pool for points of no element, which pay only the "any element" part of a cost; set it up under **Rules > Element costs**, and fill it with "Change an element pool" and the element **Colorless (no element)**.

Cards can have one element or several. When a card has several, the **first** one decides its main color in templates.

---

## 5. Resources

Resources are numbers each player has. Health is a resource. So are energy, gold, action points and victory points. Homebrew does not assume any of them.

Each resource has:

- a **starting value**, a **minimum** and an optional **maximum**;
- **generation**: how much the active player gains each turn, in which phase, and whether unspent amounts are lost at the end of the turn ("Unspent amount is lost each turn");
- a color and an icon.

A resource is also how most games are won or lost. You connect that in the [rules](#9-game-rules), for example "a player whose Health is at or below 0 loses".

---

## 6. Card types and their fields

A card type is a kind of card: Unit, Spell, Equipment, Location. The card type decides **which fields** its cards have. There is no fixed list of card properties: a Spell can have only a name, a cost and rules text, while a Unit adds Attack, Health and artwork.

### Fields

Click **Add field** on a card type and choose a kind:

| Field kind | Use it for |
| --- | --- |
| Text, Long text | Names, subtypes, rules text, flavor text. Can have a maximum and a recommended length. |
| Number | Attack, Health, Level. Optional minimum and maximum. |
| Yes/no | Flags such as "Unique". |
| Choice | A pick from a list, optionally several. |
| Tags | Free labels such as "Legendary" or "Champion". Deck rules and the leader rule can filter by tags. |
| Image | The card's artwork. |
| Element | The card's element, or several in order. |
| Keywords | Keywords the card has, with their values (Rally 2). |
| Rarity | The card's rarity. |
| Cost | An amount of each resource ("3 Energy"). |
| Element cost | An amount of each element plus "Any" ("2 Fire, 1 Any"), drawn with element icons. |
| Summoning requirements | Extra conditions for playing this one card. |
| Abilities | What the card does, built in the [ability editor](#12-abilities-and-effects). |

Each field has a **key** (a short internal name such as `attack`, used by templates and abilities), a **label** shown in the editor, a **required** switch and an optional **default**. Pick keys carefully: they are how templates, abilities and Lua scripts find the value.

### Other card type settings

- **Default template**: how cards of this type look (see [Templates](#10-templates-how-cards-look)).
- **Color**: used by templates that paint by card type.
- **Copies per deck**: overrides the game's copy limit for this type (for example 1 for Heroes).
- **Keep these cards out of decks and the collection**: for tokens and other cards that only appear during a match, such as a creature an ability creates. Players don't see them in the deck builder or their collection, no pack, reward or crafting gives them, and a deck that holds one is not valid. Abilities can still create and use them. For a single card, tick **Keep this card out of decks and the collection** in its Card configuration.
- **Play zones**: where cards of this type go when played. Leave empty to allow any zone with the Play role.
- **After play**: a zone the card moves to after its "when played" abilities resolve. Spells usually go to the discard pile.
- **Summoning requirements** that every card of this type must meet.
- **Element costs are paid**: the way this type pays element costs, if it differs from the game's default (see [Element costs](#element-costs)).
- **Speed**: Normal, or Response if these cards can be played in answer to the opponent (see [Responding](#responding)).
- **Played**: face up (the default), face down (traps, hidden cards) or the player's choice.
- **Innate keywords**: keywords every card of this type has without showing them. For example, give Units "Fighter" so they all fight the way that keyword says. They work like keywords on the card (behaviors, face-down rules, conditions that check for a keyword), but they aren't drawn on the card.
- **Visual effects**: the animations for cards of this type when they are played, when they are destroyed, and when their abilities use an action (see [Visual effects](#visual-effects)).

### Changing a card's type later

You can change a card's type at any time. Values that fit the new type move across. Anything else is **kept aside** on the card and listed under the form, with **Put back** and **Discard**, so nothing is lost by accident.

---

## 7. Rarities and keywords

### Rarities

A rarity has a name, a color and an order. Templates can color a card by rarity, and the deck rules can limit copies per rarity (for example at most 1 copy of a Legendary).

### Keywords

A keyword is a named rule a card can have: Swift, Guard, Flying, Rally 2. Each keyword has:

- a **kind**: passive, triggered or activated (a label for players);
- **reminder text** and a **description**;
- **values per card** (parameters), for keywords like "Rally 2" or "Cheaper 1". Each value has a type (number, text, choice, element, resource or card type), a default and limits;
- **behavior**: the abilities the keyword gives every card that has it, built with the same [ability editor](#12-abilities-and-effects) as card abilities. Behavior can use the card's keyword value, so one "Rally" keyword works for Rally 1, Rally 2 and Rally 3;
- **Cards with this keyword are played**: optionally forces face down or the player's choice, overriding the card type.

A keyword with no behavior is only a label. That is fine for keywords you track by hand or plan to build later.

**Keywords in card text.** Write a keyword's name in braces in any text field, like `{Swift}` or `{Rally 2}`. The card then has that keyword (also for its values), templates draw it in bold without the braces, and keyword filters find the card. Typing `{` suggests keywords as you type.

**Formatting card text.** Above rules text is a **Formatting** bar; click the caret to open or close it (it stays the way you left it). Select words and use **B**, **I**, **U**, **S**, a font, or a color. It writes markup such as `**3 damage**` that the card, the test bench, the game table and exported images all draw the same way.

**Icons in card text.** Import a picture as an **Icon** in Assets (or use **Upload icon…** in the Formatting bar). Then type its file name between tildes, like `Pay 2 ~coin.png~`, or click **Icon** in the Formatting bar and pick it. The icon is as tall as the text around it, so it grows and shrinks with the text size. `[icon=Fire]` shows the Fire element's icon.

---

## 8. Summoning requirements

A summoning requirement is a condition a card must meet before it can be played. Attach requirements to a card type (every card of the type must meet them) or to a single card through a Summoning requirements field.

Requirements are built from blocks:

| Block | Example |
| --- | --- |
| **Pay a resource** | Pay 3 Energy, or pay the card's own cost |
| **Have at least** | Have at least 5 Health (nothing is paid) |
| **Count cards in a zone** | Control at least 1 Unit; have exactly 0 cards in hand; at least 2 Fire cards in your discard pile |
| **Place on a card** | Must be played on top of a "Pup" card (evolution) |
| **Give up cards as materials** | Give up 2 Units you control (tribute or fusion); the player picks which in the card details, under Materials |
| **All of these / Any of these / Not** | Combine blocks |
| **Custom** | Described in words, or checked by a custom Lua condition effect |

When a play fails, the player sees every unmet condition in plain words, for example "needs 1 Fire in the pool (has 0)" when an element cost is short.

Not every game uses summoning. If yours does not, leave this tab empty.

---

## 9. Game rules

**Game setup > Rules** holds one rules document for the whole game. Its settings are grouped into collapsible sections so you only see the part you are working on:

- **Players and drawing**: players and turns, and drawing cards;
- **Starting the match**: mulligans, making up for going second, and opening deals;
- **Turn phases and responding**;
- **Zones**;
- **Card states and checks**: face-down cards, words for card states, and checks after every action;
- **How the game is won**;
- **Deck building**: deck size and copies, elements, custom deck rules, the leader, and card packs;
- **Element costs** (shown once the game has elements);
- **Table**.

Click a section's title to open or close it. A closed section shows a one-line summary of its current settings, such as "2 players · 7-card hand · draw 1 a turn". **Expand all** opens every section, and Homebrew remembers which sections you left open. Each setting is described below.

### Formats: more than one way to play

A game can have several **formats**, for example a quick mode with small decks, a full mode and a leader mode. Click **Add format** at the top of the Rules tab, then name and describe it. The buttons there pick whose rules you see and change.

Your game's own rules are the main format, called Standard until you type another name. Every other format follows them and can have its own version of four parts:

- **Starting the match**: starting hand, who goes first, mulligans, the bonus for going second, opening deals;
- **Drawing, turns and responding**;
- **How the game is won**;
- **Deck building**: size, copies, elements, custom rules, the leader and the second deck.

Tick "has its own rules for..." on a part to give the format its own. It starts as a copy of the main rules. Parts left alone stay the same as the main format, also when you change that later. Zones, phases, combat, cards and packs are the same in every format.

Once a game has formats, a **Format** choice appears in the Deck Builder (each deck is built for one format and checked by its rules), on the test bench, in Game Studio and in Homebrew Player. Picking a format for a match lists only the decks built for it. If you delete a format, its decks are kept and ask you to pick another one. Sealed and draft events use the main format.

### Players and turns

The number of players, the starting hand size, the maximum hand size (a player over it must discard before ending their turn), and who goes first.

### Teams

By default everyone plays for themselves. In the **Teams** section you can group players: 2 against 2, 1 against 2, 1 against 3, or your own grouping of up to 4 players. A team wins and loses together. A player who is knocked out stays out, and the team loses when its last player does.

- **Team turns**: normally the teams take turns, and the players of a team take turns within it. With **The whole team together**, teammates share one turn. One of them acts at a time, and the button **Let Player 3 act** hands over whenever they like. A phase ends when every teammate is done with it. A match state's ability that happens each turn, such as "your Mana fills up", then happens for every teammate; one that is not about "you", such as "Doom goes up by 1", happens once.
- **Shared resources**: each player has their own Health and other resources. Tick a resource to give the whole team one amount of it instead. An ability that waits for "your Health changes" then goes off for each teammate who has it, whoever was hit.
- **Teammates see each other's hands**: off by default.

Once a game has teams, targets, conditions and effects can name **your teammates** and **your whole team**, and "opponent" means everyone on another team. The start screens of the game table and the test bench ask for a deck for every seat, and each seat after the first can be played by the computer, which helps its own team.

### Zones

Zones are the places cards can be: deck, hand, field, discard pile, a command zone, a shared market. Each zone has:

- a **key** and a **name**;
- a **role**: deck, hand, play area, discard or other. A game has at most one deck and one hand zone. Cards are played to play-role zones by default;
- a **visibility**: everyone, owner only (a hand) or nobody (a deck). This is enforced by the game engine, not just hidden on screen: a player's view of the match never contains cards they may not see;
- whether **order** matters, whether the zone is **shared** by all players, and an optional **card limit**.

### Turn phases

An ordered list of phases, such as Start, Draw, Main, End. Each phase can be **skipped on the first turn**: only on the first player's first turn ("the player going first cannot attack"), or on each player's first turn. A game with no phases has one phase called "Turn". Phases matter because resources generate in a phase, cards are drawn in a phase, and abilities can trigger at the start of one. **Tapped cards untap when their controller's turn starts** is on by default.

### Secret phase

Tick **Everyone places cards in secret** on a phase to make it a secret phase. When it starts, every player places cards from their hand face down at the same time. Once everyone is ready, all cards are shown and played one after another, with their usual costs, targets and responses.

- **Cards each player places**: up to a number, or as many as they can pay for.
- **Played in the order of**: players in turn, one card each, starting with the player whose turn it is. Or pick a number on the cards, such as Speed, and whether the highest or the lowest goes first. Cards with the same number go in turn order.

Placing a card works like playing it: only cards you can play and pay for right now can be placed, and until everyone is ready you can take them back. Nothing is paid until the cards are shown. If a card can no longer be played by then, it stays in its owner's hand and the match log says why. In a secret phase cards can't be played any other way, except as responses.

The other players only see how many cards you placed. On one device, the "pass the device" screen comes up for each player in turn. A computer opponent never knows what you placed.

### Match states

A match state is something about the whole match, such as the weather, day and night or a threat level. In the **Match states** section, add one with a list of values (Sun, Rain) or a number with a smallest and largest. You can set:

- what it starts at, and whether it moves on by itself every turn or round;
- abilities that work while it has a value ("while it rains, every Unit has −1 attack"), or all the time.

Abilities change it with the step **Change a match state**, react with **When a match state changes**, and test it with the condition **A match state**. Players see every state above the table.

### Markets

A market is a row of cards for sale that refills from a common deck, for deck-building games. **Add a market** in the **Markets** section makes its two shared zones for you. Then set:

- how many cards are for sale, and whether an empty place is filled at once or when a turn starts (and whether the leftover cards are replaced);
- what cards cost: their printed cost, one of their numbers, or a fixed amount of a resource;
- where a bought card goes: your discard pile, or the top, the bottom or a random place of another zone;
- how many a player may buy each turn, and in which phases;
- the cards in the common deck and how many copies of each.

In a match, select a card in the row and press **Buy**. Cards nobody bought belong to nobody. "When this is bought" is a trigger, and the computer opponent buys too.

### Lanes and grid

Cards in play normally lie in rows. **Lanes and grid** gives them places to stand instead. It is off until you pick a board:

- **Lanes**: 2 to 7 columns that both sides share. Each player has 1 to 4 spaces of their own in every lane, and you can name the lanes. The zone must be a Play zone that each player has their own of.
- **Grid**: one board of up to 8 by 8 squares. Players 1 and 2 sit at the bottom and top edges, players 3 and 4 at the sides, and each player sees the board from their own edge.

Then choose where cards can be played (any free space, the rows at the player's own edge, or next to a card they control), whether corners count as "next to", and which card types stand on spaces. Each space holds one card, with attached cards under it. Cards that don't stand on spaces lie below the board. When there is no free space, a card can't be played there, and a card an effect brings waits beside the board until a space is free.

Cards stay where they are unless you let them move: give a card or a card type the **Move** ability from the ability library, and set its cost and how far it goes.

Abilities can ask where cards stand:

- **Where on the board** in every card filter: in the same lane, opposite, next to, within a number of spaces, or in the same row, compared with this card or another card of the ability. **Lane** picks one lane.
- The **Move on the board** step moves cards. Choose how far, who picks the space, whether cards may change places, and whether staying put is allowed.
- The **Count cards that match** condition, for example "there is no enemy card opposite this card".
- The **When a card moves on the board** trigger.

At the table, drag a card onto the space you want, or click it and pick a **Space**.

### Starting the match

- **Mulligans**: tick **Players may mulligan** to let each player, in turn order, shuffle their opening hand back and draw a new one before the first turn. Set the **most mulligans per player**, how many **cards fewer** each new hand has, and whether **the first mulligan is free**. The line under the settings spells out the hand sizes ("drawing 7, then 6 cards").
- **Making up for going second**: **extra cards in the opening hand** and **extra starting** amounts of any resource for every player who does not go first.
- **Opening deals**: move cards from the top of each deck to another zone before the first turn, optionally face down. This is how prize cards, life cards or shields work: add a zone such as "Prizes" under Zones, then **Add opening deal**.

### Drawing cards

- **Cards drawn each turn** is the draw limit for the turn.
- **Draw phase**: when the turn's cards are drawn.
- **First player draws on turn one**: turn it off to make going first less of an advantage.
- **Draw mode**: **Automatic** draws the cards when the draw phase starts. **Manual** lets the player click their deck (or the **Draw (N left)** button) during the draw phase, one card at a time, up to the limit. With manual drawing, **Draw any cards left when the draw phase ends** decides whether undrawn cards are drawn for the player or skipped.

Cards drawn by card effects are never limited by the draw limit.

### Face-down cards

- **Cards can be played face down** turns face-down play on or off for the whole game.
- **Players may reveal their own face-down cards on their turn** adds a **Reveal** button. With it off, only abilities turn cards face up.

Whether a particular card goes face down is set on its card type (**Played**: face up, face down or player's choice) and can be overridden by a keyword. A face-down card is hidden from the opponent by the engine, and its abilities do not work until it is turned face up, except abilities marked "Can be used while face down" (traps).

### Words for card states

If your game says "Exhausted" instead of tapped, or "Set" instead of face down, type your words under **Words for card states**. The match log and the card badges on the test bench and the table use them. Leave a box empty to keep the usual word.

### Responding

Turn on **Responding** to let players answer each other's actions, the way instants or quick effects work in other games. With it on:

- When something waits to resolve, the other player may play a Response-speed card, use a Response-speed ability, or **Pass**.
- **Once everyone passes** decides whether everything waiting resolves together, or one item at a time with a new chance to respond after each.
- **Skip players who have nothing they could respond with** (auto-pass) keeps play from stalling. Turn it off if you never want a pause to reveal that a player has nothing.
- Each phase can open a response window before it ends.

Card types and activated abilities each have a **Speed**: Normal (only on your own turn while nothing is waiting) or Response. The built-in **Negate** effect cancels the thing an ability responds to. Leave responding off if your game does not need it; nothing about it applies then.

### Checks after every action

State checks run after every action. Each one watches a number field: "a card in a play zone whose `health` is at or below 0 moves to the discard pile". This is how Units die in most games.

### How the game is won

Win conditions: a resource at or below a value loses (Health at 0), a resource at or above a value wins (10 victory points), and drawing from an empty deck loses. Two more are built from blocks:

- **A player wins or loses when a condition is met**: build the condition with the same blocks as summoning requirements (count cards in a zone, have at least an amount of a resource or pool, whose turn it is, the phase, all/any/not, or a custom Lua condition). It is checked for every player after every action, with that player as "you". For example "you control at least 5 Dragons: you win", or "you have 0 cards in your deck and hand: you lose". Give it a reason to show, or the condition is described in words.
- **The match ends after a number of turns**: every player's turns count. The winner is the player with the most of a resource you pick (victory points), or nobody (a draw). A tie is a draw.

Custom win conditions described only in words are not checked by the engine.

### Deck building

- **Minimum** and **maximum deck size**, and **copies of a card** (card types and rarities can set lower limits).
- **Allowed elements**, and **most elements in one deck** (for example at most 2 colors).
- **Custom rules**: a name, a filter (card type, element, keyword, rarity or tag) and a minimum and/or maximum. For example "Spells: card type Spell, at most 10" or "Champions: tag Champion, at least 1".

#### The leader rule

Tick **Each deck has a leader card (like a commander)** for games where every deck is led by one special card.

| Setting | What it does |
| --- | --- |
| Name for the leader | What your game calls it: Leader, Commander, Hero. The Deck Builder and the table use this name. |
| Which cards can lead | Tags the card must have, card types and rarities it may be. Nothing set: any card. A one-line text field counts as tags, so a Supertype of "Legendary" counts as the tag Legendary. |
| Starts the match in | A zone, such as a command zone. Default: the hand. The leader is never shuffled into the deck. |
| Can be played from there | The leader can be played from its starting zone as if from the hand. |
| Counts toward the deck size | Off by default, so a 60-card deck plus its leader is valid. |
| Every card must match the leader's elements | Each card's elements must be among the leader's. Cards with no element are always allowed. |
| Only check cards that have an elemental cost | Only a card's element cost decides whether it fits, not its element field. |
| Always allowed elements | Elements any deck may use, whatever its leader. |

### Element costs

How element costs are paid by default (each card type can choose differently):

| Method | How it pays | Familiar from |
| --- | --- | --- |
| **Pool** | Spend from the player's element pools | Lands and mana |
| **Sacrifice** | The player picks cards with the element in a zone; each pays 1, or its number field (such as Level) | Tributes |
| **Attached** | Cards with the element attached to the card | Energy cards |
| **Count only** | Have that many cards with the element, without spending them | Devotion, thresholds |
| **Custom** | Checked and paid by a custom Lua payment effect | Anything else |

With **Pool**, tick **Tap cards for what the pool is missing (such as lands)**
to pay automatically: when a card is played or an ability used and the pool is
short, the player's untapped cards are tapped for the rest. Only cards whose
ability just taps them to add a fixed amount to their own pool count (a land's
"tap for an element"); abilities with a condition, a target or another cost are
always used by hand. Cards that make one element are tapped before cards that
make several, and the log says which cards were tapped. The pool is used
first, so lands tapped by hand still count.

### Resources in matches and combat

**Resources in matches** turns each resource on, off, or onto the demo's settings. Turn Energy off when your game doesn't use it: it disappears from the match, and anything that costs Energy becomes free. **Demo energy** uses the demo's Energy (starts at 0, +2 each turn, up to 10) without changing your own Energy settings.

**Combat** decides whether creatures can attack opposing creatures, only the opposing player, or both, and whether defenders may block. It works on abilities you mark in the ability editor: set **Combat** on an attack ability to "An attack on a card" or "An attack on a player", and tick **The chosen card blocks an attack** on a blocker target (with "At least" 0). The demo's Units are already set up this way.

### The combat system

A game can fight in one of two ways, picked under **Combat**, **How cards fight**. **With attack abilities** is described above. **With the combat system**, players pick attackers and blockers and the match deals the damage, so cards need no attack abilities (any they have can't be used).

An attack goes like this:

1. The active player picks what each card attacks: a card or a player. Several cards can attack together, each with its own target. Nothing happens until they press **Attack**, so they can still change their mind.
2. Attacked players pick blockers, if blocking is on.
3. If several cards block one attacker, the attacking player splits its damage among them. A split that destroys as many as possible is filled in.
4. First strike damage is dealt, then the rest at the same time.

In a game with responses, players may respond after attackers and after blockers are picked.

Set which number deals damage, which one a card uses when it blocks or hits back, which one damage lowers, and what a player loses. If nothing destroys a card whose number runs out, a button adds that check for you. You also choose the phase to attack in, whether attacking taps the card, whether cards can attack on the turn they arrive, whether there is one attack a turn, how many cards can block one attacker, and whether damage past what destroys a card also hits its controller. With a board, an attack can reach everything, only its own lane, or a number of spaces.

**First strike**, **Double strike**, **Haste** and **Vigilance** are in the common keyword list for this system. Flying, Unblockable, Defender, Trample, Lifelink and Deathtouch work in both.

At the table, use the **Attack** panel, click a card and pick what it attacks or blocks, or drag it onto its target.

### Table

**Table** sets how the game table looks: the card back, background, playmat, colors, font, and where each zone sits. Each zone can show its cards as a pile, a row, a fan, or **held in a hand** (a curved fan like real cards in your hand), and can choose how cards drawn from it fly to the hand (slide, turn over, fade) and an effect where they land. Under **Battle screen** you can enlarge a card when the pointer rests on it (you set the delay and size), show element icons on cards, show choices and the match result in a **pop-up in the middle of the screen**, and choose how each resource and element pool looks in battle: a number, a bar (good for Health), pips (good for Energy), or hidden, with its own color and icon. There are three ways to lay it out. **Realms**, which ready-made games start with, fits the whole match in the window: both sides, your hand along the bottom, the players at the left, and the piles and the big button at the right. **Automatic layout** places zones by their role; **Designed layout** uses what you placed in the [table designer](#15-the-table-designer).

On the Realms table the **Log** button at the top right opens and folds away the match log, and the button at the top left holds leaving, conceding and the match's options. Cards get smaller, then overlap, so that every row stays in view. Click a card for its details; click the bare table to put them away. Counters on a card are drawn over its picture as a gold coin with their number and name. Colors, fonts and the card back come from the settings above, and you can move and resize everything on it in the [table designer](#15-the-table-designer).

**Table background**: pick one of Homebrew's pictures or your own. A **campaign**, a single **battle**, a **run**, a **tournament** and an **event** each have a Table background of their own too, on their settings page. A battle's goes before its campaign's, and both before the game's. During an event every match is played on the event's background, unless the player chose a table look or the match belongs to a campaign, run or tournament with its own. This works on all three layouts.

More detail: [game-setup.md](game-setup.md), [engine.md](engine.md).

---

## 10. Templates: how cards look

A template is the visual layout of a card: where the name, art, cost and stats go, and how they are styled. The card editor, the card library, the test bench, the game table and published games all draw cards with the same renderer, so what you design is exactly what players see.

### Creating a template

1. Open **Templates** and click **New template**.
2. Choose **A layout for <card type>** to start from a frame style that already places that type's fields: **Classic**, **Ornate**, **Full art** or **Minimal**. Or start blank.
   **My frames** lists frames you saved yourself. Picking one keeps its size and matches its layers to the card type's fields; a layer that shows something the card type does not have starts hidden.
3. Set it as the card type's **default template** (in Game setup, on the card type) so new cards use it.

**Save as frame** on any template (or in the designer) keeps a copy in your own frame library, with its pictures and fonts, so you can start from it in every project. **My frames** at the top of Templates renames and removes them. Each frame is one `.cfframe` file you can also share; copy one into the frames folder (**Settings > Folders**) to add it.

### The designer

- **Canvas** in the middle: click to select, drag to move, drag a handle to resize (Shift keeps proportions). **Preview card** fills the layout with any real card. **Worst case** builds the hardest card from all of yours: the longest name and texts, the biggest numbers and the most elements at once, and names every layer whose text does not fit.
- **Add** on the left: Card field, Picture box, Cost, Element icons, Keyword list, Stat badge, Text, Rectangle, Circle, Shape, Icon shape and Image.
- **Layers** on the left: the top of the list is drawn on top.
- **Properties** on the right: everything about the selected layer, or about the template (size, orientation, background) when nothing is selected.

Useful shortcuts: Ctrl+S save draft, Ctrl+Z / Ctrl+Y undo and redo, Ctrl+D duplicate, Ctrl+G group, Ctrl+C / Ctrl+V copy and paste (also into another template or project), arrow keys to nudge.

### Components

| Component | Shows |
| --- | --- |
| Card field | Any field of the card, with an optional format such as `ATK {value}` |
| Text | Fixed text with placeholders such as `{name}` or `{attack}` |
| Picture box | The card's artwork, with fit, crop zoom and focus |
| Image | A fixed image: frames, ornaments, logos |
| Cost | A cost or element cost, drawn with icons. **Show amounts as** Automatic, Repeated icons (3 Fire as three Fire icons) or Number in the icon |
| Element icons | The card's elements as icons, in order |
| Keyword list | The card's keywords on one line |
| Repeating symbols | A number as a row of symbols, such as four stars for Level 4. Pick any shape or your own icon, the most symbols to draw (a larger number shows one symbol and the number), and whether to show the ones not reached |
| Stat badge | A number on a badge shape, such as a shield for Attack |
| Shapes and Icon shape | Boxes, gems, banners, or your own uploaded icon used as a shape |

Every component can take any shape, a fill of up to 5 colors (blended or split into bands), a border, a shadow or glow, and opacity. Text has font, size, weight, outline, shadow and **shrink to fit**.

**Colors that follow the card.** Any color can be a fixed color, the card's **element color** (its first element), **all element colors** (a gradient of every element, so a Fire and Water card shows red and blue), the **rarity color** or the **card type color**.

**Placeholders and optional parts.** In text formats, `{value}`, `{name}`, `{type}`, `{element}`, `{artist}` (who made the card's picture) or any field key such as `{attack}` is replaced by the card's value. Square brackets make a part optional: `[{supertype} ]{type}[ - {subtypes}]` shows "Legendary Unit - Giant", or just "Unit" when the card has neither. Typing `{` lists what you can insert.

**Show rules** show a component only when conditions hold, for example the "Legendary" banner only when rarity equals Legendary.

**Sizes**: standard (750 × 1050), tarot, mini, square, landscape, or any custom size. Fonts are the built-in families or any font you upload.

**Self-arranging text.** Tick **Grow with its text** on a text layer and its box takes the height of each card's text, between the lowest and highest you allow. Homebrew suggests what makes room: the panel behind it stretches, the type line moves, the picture gives up the space. Change any of them in the list. Tick **As on this card** above the canvas to see the result for the preview card; untick it to move and resize the layers again.

**Curves, soft edges and blending.** **Curve** bends a text layer up or down along a circle (inline icons are left out of curved text). **Soft edge** fades a picture out at its edges. **Blend** mixes a layer with what lies below it, such as a paper texture set to Multiply.

### A style for your game

Name colors and fonts once under **Game setup → Style**, such as "Gold" or "Titles". They then appear next to every color and font in the template designer, the table designer and the front end, and changing one there changes it everywhere, on published templates too. The Style tab lists the colors your game uses most, so you can name them with a click. In a template with no layer selected, **Connect matching colors** makes existing colors follow the style without changing how they look.

### Versions

- **Save draft** keeps your working copy. Cards never see a draft.
- **Publish** saves a numbered version. Each card stays on the version it was made with, so publishing never changes existing cards by surprise.
- **Review update** shows every card before and after, and lets you update all, some or none. A single card can also be updated from the card editor.

### Template families

Often several templates should look alike: a unit frame, the same frame for spells, a darker one for bosses. Make those **variations** of one template instead of copies.

1. On **Templates**, press **New variation** on the template to start from. Pick another card type under **Made for** to have its fields matched to the layers.
2. Change only what should be different, and publish.
3. When you later publish a change to the first template, Homebrew offers it to the variations, with every one shown before and after. Each keeps what it changed itself and gets the rest as a new version. Where both changed the same thing, the variation keeps its own, and the list says so.

As with every new version, cards keep their look until you update them; **Review update** is right there after the variations are done.

In the designer, a bar at the top lists what is the variation's own. Select one of those layers and press **Reset selected to base** to make it follow again. **Take its changes over** appears when the template it follows has something new. **Stop following** turns a variation into a template of its own, and **Follow another template** does the opposite for one you already have. Variations of variations are not possible.

Projects you copy, back up or send keep their families. A template sent alone in an addon, or as part of a rule set, arrives as a template of its own.

### The design checker

**Design checker** (under Templates in the menu) looks over every card, with its versions and its back side, and lists what is hard to read:

- **Text does not fit** in its box, even at its smallest size.
- **Hard to read against what is behind it**: the text's color is too close to the background or the picture below it. An outline or a strong shadow counts as help.
- **Very small text**, below the size you pick. Sizes are what is really drawn, after shrinking to fit, at the size the card prints.
- **Text close to the card's edge**, where a cut that is a little off takes part of it away.
- **An empty box**: a picture box without a picture, or a filled box without its text.

Findings are grouped by template and layer, because one change there often helps many cards. **Show in the template** opens the designer with that layer selected. **This is fine** keeps a finding quiet on this computer. These are only hints: nothing here stops you from publishing.

More detail: [templates.md](templates.md).

---

## 11. Making cards

### The card editor

1. Open **Cards** and click **New card**.
2. Choose a card type. The **Overview** tab shows the name and simple fields; **Card configuration** shows every field of that type, including abilities.
3. Fill in the fields. The preview on the right draws the card with its template as you type, and problems (a required field left empty, a number over its limit) are shown next to the field.
4. **Save**, or **Save and add another** to keep going with the same type.

In the editor you can also:

- use the **Designer** tab to pick a different **Template** for this one card;
- **Adjust this card** to hide a layer, change a text size or move the picture crop for this card only;
- **Save as PNG** to export the card as an image;
- **Touch up…** next to a picture field to edit the picture (see below);
- **Duplicate** the card;
- use the **Effects** tab to choose this card's animations.

### Touching up a picture

**Touch up…** next to a card's picture, or on any picture in the Assets panel, opens a small picture editor:

- **Crop** by dragging the frame, free or in a fixed shape, such as the picture window of one of your templates. **Turn**, **flip** and **straighten** the picture.
- **Brightness**, **contrast** and **color**.
- **Remove a plain background**, such as a white page behind a drawing. Raise **How much** until it is gone, or pick the color yourself. It works for one plain color; it cannot cut a figure out of a scene.

Saving makes a **new picture** and keeps the original file. In the Assets panel you can switch every card that shows the old picture to the new one at the same time. Opening a touched-up picture again starts from the original with your earlier changes, so nothing is lost by editing twice.

### Your own notes, and where a card is used

At the bottom of a saved card's **Overview** tab:

- **Where this card is used** lists every deck, card pack, ability, keyword and setting that holds or names the card, with links.
- **Private notes** holds your notes and a to-do list for the card. They save by themselves, only you see them, and they are never part of a published game, an addon or a card file. In the library, cards with a note are marked, and the **Notes** filter finds them.

### A card's history

Every time a card changes, Homebrew keeps what it was, whether you changed it in the editor, with a bulk edit, an import, find and replace or a template update. Open a card and choose **History** to:

- see each earlier save, with what the next save changed;
- look at one beside the card as it is now, with a list of the differences;
- give one a name, such as "Before the buff";
- **put one back**. What the card was before that joins the history too, so nothing is lost.

The newest 100 saves of a card are kept, plus every one you named. Only you see the history: it is never part of a published game, an addon or a card file. Putting a card back needs what it used to be there: if a rarity or keyword it had is deleted, Homebrew says so and changes nothing. History starts with the first change after the update that added it, and a card deleted for good takes its history with it.

### Checkpoints

**Checkpoints…** on the Cards screen keeps every card as it is at one moment, under a name such as "Before the Fire rework". Make one before a big change.

Pick a checkpoint to see which cards changed, went or were made since. Click a card's name to see it then and now. Tick the cards you want back and choose **Put back**: only those change, and what they were until then joins their history. A card in the trash comes out of it, and a card deleted for good is made again. A card that needs something your game no longer has, such as a deleted card type, is left alone and Homebrew says why.

A checkpoint keeps cards only, not decks, notes or the game setup (for those there are deck versions and **Back up now** under Current project). Checkpoints stay until you delete them and are never published.

### Back sides (double-sided cards)

Tick **This card has a back side** under the card preview to give a card a second face. It is off by default. Use **Front | Back** above the preview to see either side, and fill in the back under **Back side** in Card configuration:

- **More information about this card**: extra text for long effects or a leader's rules. It never changes how the card plays, and empty fields show the front's values.
- **Its other side**: a different card the card turns into when an effect flips it, such as "Pay 2 Water: Water Elemental becomes Typhoon Elemental". Give the card an activated ability with that cost and the **Flip a card** step. While flipped, the card uses the back's name, stats, keywords and abilities, keeping its damage and counters. Cards are always played front up and turn front up again when they change zone (unless you tick **Stays flipped when it moves**).
- **On small cards, show**: the back side, or the game's card back until the card is enlarged.

The back side uses its own template: pick it in the Designer tab while **Back** is shown, or set a **Default back template** on the card type. When a player points at a double-sided card in a match, both sides are shown enlarged, so everyone who can see the card can plan around its back. Clicking the card opens its details, where **Front** and **Back** turn it over to read, also when enlarging is off or only for cards in hand. A leader's back-side elements count as the leader's elements for deck building.

### Versions (full art, promo)

A card can have other looks: a full art, a promo, a holiday version. In Card configuration, under **Versions**, press **Add version** and give it a name. Then fill in only what differs: artwork (and with it the artist), flavor or rules text, and rarity. Empty fields stay the same as the card. **Version shown** under the preview switches between the main card and its versions; while a version is shown, the Designer tab picks a template and adjustments for that version alone.

A version only changes how a copy looks. It always plays like the main card, and all versions together count toward the deck's copy limit.

- **In decks**: under a card in the Deck Builder, press **Normal copies** to say how many copies are which version or foil. One deck can hold a normal, a foil and a full art copy of the same card, and each shows as itself in the hand and on the field.
- **In packs**: give a version a **Share of pulled copies** to make it turn up in packs. 5% means one in twenty pulled copies of this card is that version, and any copy can also be a foil. Players collect versions separately, and owning any version unlocks the card.
- **In the published game**: a player's own decks show every kind of copy they own, one of each first, and players can change that under each card of the deck. In a game without card packs, every version is free to pick.

### Living artwork

Give a card's picture depth. In Card configuration, press **Add living artwork** and put up to three pictures with see-through parts on top of the card's picture: the hero, the sparks in front. Each layer has its own **Movement**; nearer layers usually move more, and below zero a layer moves away from the pointer.

The layers drift while the card is shown large and the pointer moves over it: in the card editor, enlarged in the library, the Deck Builder and matches, in the collection and when a pack is opened. Small cards, printed cards and saved images show the layers lying still, and so does everything when a player turned **Animations** off or their computer asks for less motion.

Draw the layers at the same size as the picture, so that they line up. The crop and zoom of the picture apply to all of them. A version or a back side with its own picture has its own layers; one without shows the front's.

### Visual effects

**Game setup → Visual effects** holds the animations: a fireball that flies to its target, a heal that glows, a shatter when a unit dies. Start from a preset and change the layers, colors, glyph, size and timing; **Preview** plays it. Card types pick the defaults (played, destroyed, per action), and each card's **Effects** tab can change them, change their color, size or speed, or turn one off. The **Animations** checkbox on the test bench and in Game Studio turns them all off. Details: [visual-effects.md](visual-effects.md).

**Game setup → Rules → Sound and music** picks a sound for match and front end events (a card played, an attack, damage, cards drawn, a pack opened, a button pressed and more) and the menu and battle music, each with its own volume. **Upload sound…** in any picker imports an MP3, OGG, WAV or FLAC file. Players set their own volumes under **Settings → Sound** (or the game's Settings screen in Homebrew Player), and the **Sound** checkbox on the table bar turns sound off. Details: [sound.md](sound.md).

### The library

- **List** and **grid** views. The grid shows every card drawn with its template.
- **Search** covers names and all text on the card.
- **Filters** by type, element, rarity, set, keyword and private notes, and **sort** by any field. **Add a field filter** as often as you need ("attack at least 3" and "text is empty"); a card has to pass all of them.
- **Saved searches** keeps the filters and sort order you set under a name, in the project, so you can come back to them in one click.
- Tick cards to **duplicate**, **bulk edit** (set, clear, add to or remove from one field on many cards), **export** or **move to trash** them together.
- **Find and replace…** changes a word in card names and text on many cards at once. **Show matches** lists every change first; untick the ones you don't want, then **Replace**. With cards ticked, it can look at only those.
- **Save images…** saves the ticked cards, the cards you filtered, or all of them as PNG pictures in a folder, one file per card, at full, half or quarter size.
- **Trash** keeps deleted cards until you restore them or empty it.

### The status board

Choose **Board** beside List and Grid to see your cards in columns by how far along they are: Idea, Needs art, Testing and Done to begin with. The search and filters above still decide which cards are shown.

- **Drag** a card to another column, or pick one from the small menu on the card. Tick several cards to drag them together.
- **Edit columns** renames, adds, removes and reorders the columns. Cards of a removed column go back to "No status"; the cards themselves do not change.
- The **Status** filter works in every view, "Set status" in the bar of selected cards sets many at once, and a card's status is also in its **Private notes**.

Like notes, a card's status is only for you and is never published.

### The set planner

**Set planner** in the sidebar helps you plan a set before, or while, you make its cards.

1. Create a plan. It counts every card in the project; pick a card set or a status of the status board to count only those cards.
2. Add **slots**. A slot says how many cards you want of one kind: a card type, an element, a rarity, a total cost from and to, or any mix of them. "Add many slots" makes one for each element and rarity at once.
3. Your cards fill the slots by themselves. The planner shows how many are filled, what is still missing, and which cards have no slot. Click a slot's count to see its cards.

A card fills one slot at most. When it fits several, the planner puts it where it fills the most slots. **Make a card** opens a new card with the slot's type, element, rarity and set already filled in. A plan never changes a card, is saved as you type, and is never published.

### The table: many cards at once

**Table** in the view buttons of the Cards screen shows one card type like a spreadsheet: a card a row, a field a column. The search and filters above work here too.

- Click a cell and type to replace it. Enter or a double-click changes what is there; Enter goes down, Tab goes right, Esc gives up.
- Drag over cells, or hold Shift, to select several. **Fill down** (Ctrl+D) copies the top row of the selection to the rest; so does dragging the small square at its corner. Delete empties cells.
- Copy and paste work with Excel, Google Sheets and LibreOffice, both ways. One copied cell fills the whole selection.
- Entries of a list go in one cell with ";" between them, such as "Swift; Armor 2" or "2 Fire; 1 any". Point at a heading to see what its column takes.
- **Columns** picks what to show and in which order. Drag a heading to move it, or its right edge to make it wider.
- Artwork and abilities are shown but can not be typed: click one to open the card.

Nothing is saved until you choose **Save changes** (Ctrl+S). Changed cells are tinted. A cell that can not be saved turns red and says why; its card waits while the others save. Undo (Ctrl+Z) takes back changes you have not saved. Unsaved cells stay while you look at other screens, until Homebrew closes. If a card changed in another window in the meantime, only a cell that both changed asks you to look again.

### Importing artwork for many cards

**Import artwork…** in the card library takes a whole folder of pictures and matches them to your cards by file name: `Ember Scout.png`, `ember_scout_v2.jpg` and `012 - Ember Scout final.webp` all find Ember Scout. Add `(back)` for the back of a double-sided card.

Every match is listed before anything changes. Names that are only similar are shown but not ticked; type another card's name next to a picture to change where it goes. **Leave cards that already have a picture** fills only the empty ones. After applying, **Undo** puts the earlier pictures back.

### A card gallery to share

**Export… → save a card gallery** writes a folder with a web page of your cards: search, filters by type, element, rarity and set, and a large view of each card with its text and artist. Open `index.html` in any browser, without the internet, or put the folder on a website. Homebrew uploads nothing.

### Importing and exporting cards

Cards export to JSON (for moving between Homebrew projects) or CSV (for editing in a spreadsheet). Importing always shows a **preview** first: what will be added, replaced or skipped, and a problem line for any row that cannot be imported. A bad row never affects the others.

**Any spreadsheet.** Choose an Excel workbook (.xlsx, which Google Sheets and LibreOffice can also save) or a CSV file with your own headings, and Homebrew asks what each column is:

1. Pick the **Sheet** and the row the headings are in, if the guess is wrong.
2. Pick the **Card type**, or let a column say it.
3. For each column choose what it **becomes** (the name, or a field), or leave it out. Usual headings such as "Atk" or "Colour" are recognised.
4. Choose what happens to cards that are **already in the project** (same type and name): leave them alone, change them to match the sheet, or add every row as a new card. Changing a card touches only the fields that have a column, so abilities and looks stay. An empty cell empties the field.

The next time you import a sheet with the same headings, your choices are filled in, so you can keep designing in a spreadsheet and bring the changes over.

More detail: [cards.md](cards.md).

---

## 12. Abilities and effects

Abilities are what cards do. They are structured data built in a visual editor, never free text that Homebrew would have to guess at, so the engine always knows exactly what a card means.

Abilities live in two places:

- on a card, in a field of the **Abilities** kind;
- on a keyword, as its **behavior**, so every card with the keyword gets it.

### The four blocks

Every ability is built from four blocks:

| Block | Question it answers | Examples |
| --- | --- | --- |
| **When** | What sets it off? | When played; when it enters or leaves a zone; when drawn; when destroyed; at the start or end of a turn; at the start of a phase; when a value or resource changes; when turned face up; **activated** (the player uses it, with a cost, optionally once per turn); **ongoing** (always applies while the card is in a zone) |
| **If** | Is there a condition? | The opponent controls a Unit; this card has Swift; it is your Main phase; Fire is strong against that card |
| **Choose** | Who or what does it affect? | One enemy Unit; up to two of your cards; all Units in play; the opponent; picked at random |
| **Do** | What happens? | Deal damage, draw, move, give a keyword; "if… otherwise…"; "for each…"; flip a coin; roll dice; draw from a random table; repeat; do something later; remember something; "you may…"; "choose one…" |

Under the editor, a **plain-language preview** reads the ability back as a sentence, for example *"When this card is played, if your opponent controls a Unit: deal 3 damage to one enemy Unit."* **Use the preview as text** copies it into the card's rules text, which you can then reword.

**Copy ability from…** (next to **Add ability**) reuses an ability you already built: pick any card that has abilities, then one of its abilities, and a copy is added here to edit freely. Its card list updates on its own whenever a card is saved, renamed, duplicated, deleted or imported.

In **Choose**, the **Card** setting narrows a group to one specific card from your project, such as "summon a *Fire Drake* from your hand". Like every card list in the ability editor (including **Create a token**), it updates the moment a card is saved anywhere in the project, without closing the editor.

### Example: a burn spell

To make "When played, deal 3 damage to an enemy Unit":

1. On the Spell card, add an ability.
2. **When**: this card is played.
3. **Choose**: add a target group, cards in the opponent's Field, card type Unit, 1 card, chosen by you.
4. **Do**: add an effect, **Deal damage**, amount 3, card field `health`, target the group from step 3.

### Example: a keyword with a value

To make "Rally N: when this card is played, your other Units get +N Attack this turn":

1. In **Game setup > Keywords**, create Rally and add a value called `amount` (number, default 1).
2. In its behavior, add an ability: **When** this card is played; **Choose** all your Units in play, not this card; **Do** Modify a value, field `attack`, amount *the keyword's value* `amount`, until end of turn.
3. On any card, write `{Rally 2}` in its text or add Rally to its keywords field with the value 2.

### Dice and random tables

**Roll dice** and **Draw from a random table** are steps in the **Do** block. A roll has a result name, such as `roll1`. Later steps can use it: set a number's **From** to *A result*, or add an "If…" step with the condition *A result*. Example, "Roll a die; on 5 or more, draw 2 cards":

1. **Do**: Roll dice, 1 die, 6 sides.
2. Add a step: If…, condition *A result*, at least 5, then Draw cards, 2.

A random table has rows with a name, a chance and their own steps. The editor shows each row's chance as a percentage. Both are written in the match log.

### Repeating steps

**Repeat steps** does its steps a number of times, until something is true, or as long as the player wants to. **At most** stops the last two, so an ability can never run forever.

### Doing something later

**Do something later** waits for the start or end of a turn or the start of a phase, then does its steps. To make "Remove a Unit from play; at the start of your next turn, return it":

1. **Choose** one Unit.
2. **Do**: Move cards to your removed zone, then Do something later, at the start of a turn, your turn, with a Move cards step on the same target.

In a match, **Waiting to happen** above the log lists what is coming.

### Remembering a choice

**Remember something** lets a card keep a card, player, element, card type or number under a name you pick. The card's other abilities can then use it. Example, "When played, choose an element. When you play a Unit of that element, draw a card":

1. First ability, **When** played: Remember something, *An element someone chooses*, remembered as `color`.
2. Second ability, **When** a card is played, one of yours: set **Matches what this card remembers** to *color*. **Do**: Draw cards.

These choices only appear once one of the card's abilities remembers something. Selecting the card in a match shows what it remembers. It is forgotten when the card comes into play again.

### Bidding and voting

**Players bid** lets players bid a resource while the ability happens. Choose who bids, what they bid, the lowest bid, who pays (only the winner, or everybody) and what a tie does. The winner pays, and the steps under it can use the winner, the other bidders and the winning bid. With secret bids nobody sees a bid until all are in. Bidding nothing is always allowed.

**Players vote** offers two to six options, each with its own steps. The option with the most votes happens. Votes can be open, one after another, or secret.

**Everyone picks in secret** asks each player for a choice that is only shown once everybody has picked:

- **One of a few options**: the steps of an option happen once for every player who picked it, with "The player who picked it" as the player. The result is how many different options were picked, so 1 means everyone picked the same.
- **A number**: steps for each player can use that player's number, and the steps afterwards can name who picked the highest (or lowest) and use all numbers added up.
- **One of their own cards**, from their hand or another zone: steps can use each picked card.

On one device, secret bids, votes and picks use the "pass the device" screen, and a computer opponent never sees yours.

### The ability library

**Ability library…** in the ability editor offers ready-made abilities, such as "Burn a card" or "Draw when your cards are destroyed". Pick one, fill in the blanks, and it is added as an ordinary ability that you can change like any other. The names and fields come from your own game.

### Rules text that writes itself

Tick **Write this from the abilities** below a long text field in the card editor, and Homebrew writes the card's rules text for you: one line for each ability, in the same words as the preview in the ability builder. **Keywords first** puts the card's keywords on top.

- The text changes by itself when an ability changes, and also when something it names is renamed: a resource, a zone, a keyword, another card or a shared ability.
- An ability with its own text uses your words. That is the way to word one line yourself and leave the rest to Homebrew.
- The field can't be typed in while the switch is on. If you change such a text in the table or by importing a sheet, it is written again from the abilities. Untick the switch to keep the text as it stands and edit it.
- Both sides of a double-sided card can have it.

No card is changed until you tick it.

### The ability checker

Homebrew looks for abilities that are probably a mistake and says so in yellow, beside the ability in the card editor. **Effects → Ability checker** lists what it found in the whole game, with links.

- **It can never happen**: a trigger, a cost or a condition that this game's rules make impossible, such as waiting for a phase that nobody has.
- **It finds no target**: no card in the game is what the ability asks for.
- **It never ends**: abilities that set each other off forever. A match stops such a loop, but the card doesn't do what you meant.
- **The text says another number**: the card says "Deal 3 damage" and the ability deals 2.

These are hints. You can always save the card, and **It's fine** hides a hint you don't agree with on this computer.

### Try it here

**Try it here**, below an open ability in the card editor, runs that ability at once on a pretend board. The card doesn't have to be saved, and no match, card or deck is changed.

- The board has some of your cards on both sides, with cards that fit what the ability asks for. The card itself is where the ability works.
- When the ability needs a choice, such as a target, you make it. **Choose again** starts over with the same cards and dice; **Try it again** uses new ones.
- **Before** and **After** show the board, with everything that changed marked.
- The ability runs as if its trigger had just happened, and its cost isn't paid. When its condition isn't true on the pretend board you are told why, and **Run it anyway** skips the condition.
- An ongoing ability is shown as the board without it and with it.

Later effects ("at the end of the turn") don't happen here; use the [test bench](#14-testing-on-the-test-bench) for those.

### Shared abilities

Press **Share…** on an ability to use the same one on many cards. Other cards then add it with **Use a shared ability**. Changing it, on a card or in **Effects > Shared abilities**, changes it everywhere at once. **Make it this card's own** stops following the shared one. Removing a shared ability leaves every card with its own copy, so no card loses anything.

### Built-in effects

| Effect | Does |
| --- | --- |
| Deal damage, Heal | Lower or raise a card's number field, or a player's resource |
| Modify a value, Set a value | Change a card's number for a duration |
| Change a cost | Make cards cheaper or more expensive |
| Draw cards, Discard | Players draw; cards or random cards from hand are discarded |
| Move cards, Destroy, Sacrifice | Move cards to a zone (top, bottom or random), to the discard pile, or sacrifice your own |
| Attach, Detach | Attach cards to another card, so they move with it |
| Summon | Put cards into play without playing them |
| Create a token | Make copies of a card that come from no deck |
| Give a keyword, Remove a keyword | For a duration |
| Change a resource, Change an element pool | Add, subtract or set |
| Shuffle, Counters | Shuffle a zone; add or remove named counters |
| Tap or untap, Turn face down or up | Change a card's state |
| Negate | Cancel the ability this one responds to (needs Responding) |
| Go to a phase | Skip ahead to a later phase, or end the turn |

**Durations** for lasting changes: permanent, until end of turn, until end of phase, a number of turns, or while this card stays where it is. Any change to a card ends when the card changes zone.

### Custom effects

When the built-in effects are not enough, a Lua script can add new ones. Installed custom effects appear in the ability editor next to the built-in ones, with a settings form built from their parameters, so the people making cards never see code. See [Writing custom effects in Lua](lua-guide.md).

The **Effects** screen lists every effect available to the editor, effects that cannot be used and why, the custom effects this project uses, and **Reload** to pick up newly installed ones.

### Writing your own effect

**Effects > New Lua effect** starts from a small working example, filled in with your game's own fields and resources. The editor has four parts:

- **Code**, with colors, line numbers and problems shown as you type. Click a problem to go to its line.
- **Details**: the effect's name, id, what it acts on, what it is allowed to do, and its settings. Settings are what a card maker fills in, such as an amount.
- **Test run** (or Ctrl+Enter): runs the code as it is now, saved or not, on a pretend board made of your cards. It shows the script's log, what it asked for, what happened, and the board before and after with every change marked. If it fails, it shows the line. No match or card is changed.
- **What code can use**: click a line to put it in the code. **Names in this project** has the ids of your zones, fields and resources.

**Save** makes the effect available in abilities straight away. Choose to keep it on this computer for all projects, or in this project so it travels with it. Homebrew keeps the last 20 versions of every effect you save; **Earlier versions** brings one back into the editor. Unsaved work stays while you look at other screens, until you close Homebrew.

An effect somebody else made opens for reading and trying. Make a copy to change it, or choose to change the original.

More detail: [mechanics.md](mechanics.md).

---

## 13. Decks and the Deck Builder

### Building a deck

1. Open **Deck Builder** and click **New deck**.
2. On the left is your **collection**, with search and filters for card type, element, keyword, rarity, set, tag and cost. Click **+** to add a copy.
3. On the right is the **deck**, grouped by card type, with − and + for copies.
4. A box shows the deck size, each custom rule's count and every problem, updated as you go. Cards involved in a problem are marked.
5. **Save deck**.

In a game with several [formats](#formats-more-than-one-way-to-play), pick the deck's **Format** under its description first.

A deck that breaks the rules can still be saved, so you can keep unfinished decks. It just cannot be used in a normal match.

### Deck tools

Under the deck's buttons:

- **Sample hands** deals opening hands from the deck with your game's own hand size, mulligans and draws. **Next turn** draws on. The table below shows how likely it is to have a card, or any card of a type or cost, by each turn.
- **Finish my deck** suggests cards that fill the deck up to a legal size, or to a size you type. It fills what the deck lacks in card types, costs and elements, puts cards your deck rules ask for first, and never breaks a rule. What a deck should look like is learned from your other valid decks of the same format (or from your cards, while you have none). Each suggestion says why it is there. Change how many copies to take, or click **Swap** to get something else, then **Add**. Players have this too, with the cards they own.
- **Deck as text** shows the deck as a plain list ("3 Ember Scout") to copy into a message. Paste another list over it to build that deck, or add it to this one. Lines that name no card of your game are pointed out.
- **Versions** lists earlier saves of the deck. Pick one to see what changed since, give it a note, or **put it back**. The deck as it was before goes in the list too, so nothing is lost. Versions with a note always stay; of the others, the newest 100 do.
- **Deck picture** makes one image with every card, its number of copies and the cost curve.
- **Card images** saves each card of the deck as its own PNG picture.

### Leaders

In games with a leader rule, click **★** next to a card in the collection to make it the deck's leader. The leader box shows it, its elements and which elements other cards may use. Tick **Only cards that fit the leader** to hide cards that would break the element rule.

### Second decks

In a game with a second deck (a side deck, a spellbook), build it right next to the main deck: the section named after it has **Paired …**. Pick **New …**, then add cards with the second button in the collection. **Save deck** saves both. Playing the main deck then brings its second deck everywhere: at the table, in campaigns, runs and tournaments, and online. That goes for the opponents' decks too, so pair a second deck with every deck an opponent plays. Players do the same in the published game: in the Realms front end they choose the leader first, then the main deck, then the second deck.

If leaders set deck rules in your game (**Leaders can set player stats** is on), picking another leader keeps the main deck and empties its second deck, because that was built for the old leader. Nothing is saved until you click **Save deck**.

A game you published before needs publishing again to carry the pairs, and players need the updated Homebrew Player.

### Sharing and printing decks

- **Export** saves the deck as a `.cfdeck` file. **Import deck** (top of the Deck Builder) adds it back as a new deck. A file from your published game in Homebrew Player imports here too, and a deck you export here imports into the published game, because cards are matched by their key in the game, not just by name. Cards with no match are listed and left out.
- **Print sheets** saves every card of the deck at its real size on US Letter or A4 pages, as PNG images in a folder you pick, with a small gap between cards (2 mm by default) for cutting them out. Print them at **actual size** (100%), not "fit to page". Choose **Low-ink playtest slips** under **Print as** for plain black text cards to slide into sleeves. Homebrew remembers what you printed: new and changed cards are marked, and **Only new and changed cards** prints just those next time.
- **Print-shop files** (under **Print as** in Print sheets) are for a print shop or careful printing at home: a PDF of sheets with **bleed**, **cut marks** and a page of matching **backs** behind every page of fronts; a PDF with one card per page; or a picture per card for card printing websites. Print the deck or one of every card. If the backs do not line up, change the edge your printer turns the paper on.
- **Tabletop Simulator** saves the deck for that program: card sheets, a card back and a `.json` file. Save into its `Saved Objects` folder (`Documents\My Games\Tabletop Simulator\Saves\Saved Objects`), then pick the deck in the game under Objects, Saved Objects. Before playing online, upload the pictures with the game's Cloud Manager and save the deck again, or other players will not see them.

Players have the same Export, Import deck and Print sheets buttons on the Decks screen of a published game.

### Card packs

Card packs are optional. Turn on **Use card packs to unlock cards** at the top
of the **Card packs** tab (the same switch is in Game setup, Rules, under Deck
building). Then:

1. Untick **Unlocked by default** for the cards players should have to earn.
   Ticked cards are in every player's collection from the start. You can also
   set this on a card in the card editor.
2. Make packs with **New pack**: a name, a tagline, colors, a picture and an
   optional foil shine for the outside, how many cards a pack holds, and which
   cards it can hold. Rarity weights decide how often each rarity comes up
   (0 means never); the list shows each card's chance per pull.
   Under **Cards in this pack**, choose **Every card that fits a filter** to fill
   the pack by elements, tags, card types, rarities, keywords, sets or cost
   instead of ticking cards one by one (see
   [Packs by filter](#packs-by-filter)). Short on ideas? Click **Generate
   packs…** (see [Generating packs](#generating-packs)).
3. Choose what a pulled card gives: an unlock (any number of copies, within
   the deck rules) or one copy.
4. Leave **Opening effects** on for sparks, a burst of light and glows in each
   card's rarity color, and tick the rarities that get a **big reveal**.
   Card versions set their own chance on the card (see
   [Versions](#versions-full-art-promo)).
5. Click **Try opening** to open the pack (or up to 5 at once) the way players
   will. Nothing is unlocked.
6. Open the **Pack test** tab (or **Test as a player** on the Card packs tab)
   to play through your packs like a new player of the published game: every
   pack is listed, you start with the cards unlocked by default, and each pack
   you open adds to a test collection, with "New!" on cards you did not have.
   The test collection is kept when you switch tabs; **Start over** forgets it.
   It uses the saved pack settings and never changes your project.
7. Choose **How players get packs**: whenever they like, or **earned by playing
   matches**. Earned packs have a number of packs a new player gets, packs per
   win and per loss, and the turn a match must reach to earn anything (so
   conceding at once earns nothing). Earned packs can be spent on any pack.

In the published game, **Open packs** sits next to Play and Decks. Players
pick how many packs to open (1 to 5) and drag across the top to tear them open and click the cards to flip
them. Their decks can only use cards they have unlocked, and premade decks
with locked cards cannot be played until those cards are unlocked. In a game
that earns packs, the Packs screen shows how many packs the player has to
open, and the end of each match says what it earned. Player 1's result counts:
in a hotseat match, that is whoever sits as Player 1. Homebrew's own Deck
Builder and test bench always use every card.

Under **Where players get it**, a pack says where it can be found. Tick **Campaign only** and the pack leaves Open packs and the shop: players find it only at a campaign's stops, in a campaign's shop or on a run.

### Shop

The **Shop** page on the left builds the shops players browse, with the real shop next to its settings. **Make a shop with tabs** starts one with a tab for card packs, one for cards and one for decks, and turns on card packs and a currency if the game had none.

- **Tabs**: click a tab in the picture to fill it. Rename it, move it left or right, take it away, or add another with **+ Tab**. Players scroll through each tab.
- **Card packs**: set the price of each pack and choose which packs the tab shows.
- **Cards**: click **Add cards**, search or filter, pick as many as you like and give them one price. **Sell something** adds anything else the game can give, such as looks, titles or currency. Open a thing for sale to change its price, limit how often a player can buy it, or put a word such as "New" on its corner.
- **Decks**: choose which decks are for sale, and their prices.
- **Money** at the top has every currency: the shop's own, and as many others as you like. Anything in a shop can cost any of them. **Add an event currency** makes one that is earned only on the days you choose; leave **What is left is gone after the last day** ticked to start each event anew.
- **Limited time** on a thing for sale, a pack or a deck sets its first and last day. Players see how long is left, and it leaves the shop by itself. Days go by the player's own clock.
- **Banners at the top** puts a large picture at the top of the shop, with a countdown while it has a last day. Its button buys one thing or opens a tab.
- **Daily deals** offers a few things cheaper, different ones each day. Choose what can be a deal and how much is taken off; tick **Only as a deal** to sell something in no other way.
- **Bundles**: open a thing for sale, then **Bundle, name and picture**, to put more things and whole decks into it for one price. Its limit can be for good, per day or per week.
- **Sell for real money** on a thing for sale gives it a price in real money instead. See [Selling for real money](#selling-for-real-money).
- **Design its screen** changes the background and everything around the shop.

If no button in your front end leads to a shop yet, the page offers to add one. In a game without a front end, the shop stands next to Play and Decks.

### Packs by filter

With **Every card that fits a filter**, tick what the pack is about, such as the element Fire and the tag Dragon. Inside one group any tick will do (Fire or Water); across groups a card needs a match in each (Fire, and also a Dragon). Cards you make later join the pack by themselves when they fit. Untick a card in the list to leave it out for good, or click **Turn into a hand-picked list** to stop following the filter and tick cards yourself. An element, card type, rarity, keyword or set that a pack's filter uses cannot be deleted until you take it out of the filter.

### Generating packs

**Generate packs…** on the Card packs tab makes finished packs for you to choose from.

1. Choose how many packs you want (3 to start with, up to 12) and what to build them around: elements, tags, card types, keywords or sets, and mixes of two. **Only use some cards** limits which cards may be in any of them.
2. Set the cards per pack, the fewest cards a pack may choose from, how rare the rare cards are, and whether every pack promises a better card. If the game has a shop, you can set a price.
3. Click **Make packs**. Each pack comes with a name you can change, colors, its rarities, and the list of cards it can hold. **Swap** replaces one with another idea; **Remove** drops it.
4. Tick the packs you like and click **Keep ticked**, or use **Keep all** or **Remove all**. **Replace the unticked packs** keeps the ticked ones and makes new ideas for the rest. Nothing is saved until you keep a pack.

Tick **Players must pull these cards** before keeping to lock the packs' cards at the same time. Kept packs are ordinary packs: change anything about them on the Card packs tab.

### Guaranteed pulls

Under **Guaranteed pulls** on a pack, click **Add a guarantee** to promise a rarity: tick the rarities that count, how many cards, and within how many packs. 1 means every pack; 10 means a player never opens more than 10 of that pack without one. Players see the promise under the pack, with how many packs are left until it comes true. Give a rarity a weight of 0 to make it come only through its guarantee.

### Crafting

Tick **Players can craft cards** under **Crafting** on the Card packs tab to let players break spare copies down into a material and make the cards they are missing. Name the material (Dust, Shards, anything), and for each rarity choose what a copy gives and what making one costs; untick either one to rule it out for that rarity.

In the published game, players click a card in their collection to make it or break copies down, or use **Break down all spares**, which never touches foils or copies their decks can use. **Can make** shows only the cards they can afford. Try it in the **Pack test** tab.

### Sealed and draft

Under **Card packs**, **Sealed and draft**, a game can offer events where a
player builds a deck only from packs opened for it:

- **Sealed**: choose the packs a player opens (up to 30). Three computer rivals
  open the same packs.
- **Draft**: choose how many drafters sit at the table (2 to 8, the player
  included) and the pack for each round. Each drafter opens the round's pack,
  takes one card and passes the rest, left then right, until the packs are
  empty. The computer drafters favor rarer, stronger cards and settle into
  two elements.
- **Decks**: the fewest and most cards, **free cards** (like basic lands)
  that any event deck can add freely, and whether the game's copy limits
  still apply.

Packs do not have to unlock cards for this: event cards never join a player's
collection. The **Sealed & draft test** tab runs events the way a player
will (Build it for me fills a deck automatically), and a Play button next to
each rival starts a match in Game Studio. In the published game, **Sealed &
draft** sits next to Play and Decks. More detail: [limited.md](limited.md).

### Rewards

The **Rewards** tab gives players of your published game something to reach for. Use only the parts you want; nothing shows until you add it.

- **Achievements**: goals a player reaches once. Choose what to do (win, finish or win matches in a row, play certain cards, deal damage, open packs, collect or craft cards) and how many. Under **Only some matches** you can ask for a deck with only certain cards, such as "win with only Water cards", a certain opponent, or a quick win. Homebrew writes the goal out as a sentence so you can check it. Tick **Secret until reached** to keep one as a surprise.
- **Quests**: goals that come and go. Fill a daily and a weekly list, choose how many come up at a time, and tick **Players get quests**. They change by the player's own clock, without the internet.
- **Rewards for both**: a currency, pack points, packs, cards, a title for the profile, a look, a deck, or an Unlock Pack. They are given at once.
- **Tournaments**: brackets or leagues against computer rivals; see below.
- **Looks**: avatars, outlines around avatars, deck boxes, sleeves, card backs, playmats and table designs. Give a look to everyone, sell it, or make it a reward. Under **Premade decks**, dress the decks you publish.
- **Outlines** go around the player's profile picture. Pick a shape (a metal ring, beads, rope, sun rays, flames, a laurel, gems and more), two colors, a thickness, and whether it glows or moves. Or choose your own picture with a see-through middle. Players put one on in their profile.
- **Currencies**: more currencies next to the shop's, each with its own name, icon, picture and match earnings. A pack or a deck in the shop can be sold for any of them.
- **As a player** shows the pages the way players see them.

In the published game, players find **Achievements** and **Looks** next to Play and Decks. On the Looks page they buy looks and give each of their decks a box, sleeves, a card back and a playmat, which both players see at the table. In a front end you designed, add buttons that open **Achievements and quests**, **Looks** and **Tournaments**. More detail: [rewards.md](rewards.md).

### Events

The **Events** page on the left gives players reasons to come back. Use only the parts you want.

- **Events**: click **Add a ready-made event** for one with a currency, quests and a reward track, or start with an empty one. Write its name, days and banner once, then tick what comes and goes with it: currencies, things in the shop, card packs, decks, campaigns and reward tracks. All of it opens on the first day and closes after the last. Tick **Every year** for a holiday that comes back by itself. The picture on top shows the next twelve months.
- **What is left when it ends**: the event's currency can be gone, stay for the next time, or turn into another currency at the rate you choose.
- **Daily gifts**: a calendar with one gift for each day a player opens the game. It can start over after the last gift, and missing a day can cost nothing or go back to the first gift. **Design the page players see** opens its page in Front End.
- **Reward tracks**: points from matches and quests unlock one prize after another. Tick **Only for a season** to give a track its own days.
- **Bonus codes**: click **Add a bonus code**, type a word or click **Make one up**, and choose what it gives: currency, cards, packs, a whole deck, a look, a title or an Unlock Pack. Players type it under **Enter a code** and get it once. You can write what they read, let it work only on some days, or switch it off with **Works**. Homebrew can't limit how many players use a code, because games work offline.
- **Unlock Packs**: packs that hold rewards rather than cards. Give one a name and a look, choose what is **Always in it**, and add things **By chance** with how likely each is. **Try opening it** shows how it feels. Under **Sell it**, tick a shop and set a price, or choose the pack as a reward of a code, a quest, a gift or a prize. Players see what can be inside, and how likely it is, before they buy.
- **As a player** shows the pages the way players see them.

A deck you give as a reward or put into an Unlock Pack is hidden from players until they get it.

Days go by the player's own clock, without the internet. If no button in your front end leads to these pages yet, the page offers to add one. More detail: [events.md](events.md).

### Pop-ups

**Pop-ups**, under Events, are the banners that take turns on the Home tab of the Realms template: a new set, a video, a campaign, an event or anything else. Show up to five.

1. Under **Add a pop-up about**, click what it is about. Its words, picture and cards are filled in from your game.
2. Change the words, the button and the background. The button can open a part of your game or a web page, such as a video on YouTube. Players see the address and are asked before their browser opens it.
3. Under **Cards and a pack**, click one of the five places and pick a card for it, then click **Pack** and pick the pack. **Fill all of them from a set or pack** picks the five rarest cards for you, which is the quickest way when a new set comes out. Instead of cards you can show a picture of your own, or nothing.
4. The arrows change the order, the switch turns one off without losing it, and **Only on some days** shows it by itself on those days.

The picture shows the banner as players will see it. Click **Save changes** when it looks right.

### Trying your game as a player

**Try as a player**, on the Events, Shop and Themes pages, opens your saved game in its own window, just as players will get it. Choose a **new player** who has nothing yet or a **rich player** who can buy everything, and the day it should be there. The bar at the top of that window goes to the next day, back to today, or swaps the player. Nothing you do there changes your project, your published versions or your own games, and it is all deleted when you close the window.

### Tournaments

In the **Rewards** tab, under **Tournaments**, click **Add a tournament**:

- **Format**: a bracket (lose a match and you are out) or a round robin (everyone plays everyone).
- **Decks**: players bring their own deck, or everyone builds one from packs opened or drafted for the tournament. Sealed and draft tournaments use the packs chosen under **Card packs**, **Sealed and draft**; the events there can stay off.
- **Players** (3 to 16, at most 8 for a draft) and whether a match is one game or the best of 3 or 5.
- **Rivals**: tick the computer opponents you made that take part. The other seats go to unnamed rivals at the level you choose. With players' own decks, rivals bring the premade decks you publish.
- **Entry fee and prizes**: prizes go by place, such as one for the winner and one for 4th place or better.

In the published game, players find **Tournaments** next to Play and Decks. They play their own matches at the table; the matches between rivals are decided by chance, with stronger opponents winning more often. A tournament waits between matches, and leaving a match does not deal a better hand.

### Campaigns

The **Campaigns** page on the left builds a map players travel through, stop by stop. Click **Add a campaign** and pick a ready-made map: The road, Fork in the road, The tower or Grand journey, on the land you choose. It comes with your own decks, opponents, packs and cards at its stops, so it can be played at once, and everything can be changed. You can also start with an empty map. Then:

- **Map and stops**: drag stops from the strip above onto the map, or double-click an empty place. Drag the arrow of a stop to another one to draw a path, or to an empty place for a new stop; a stop opens when the one before it is done. **Still to do** lists what is missing, and a click leads there. **Tidy up the map** spreads the stops out for you, and the Delete key removes the picked one. Click a stop to set what it does, how it looks on the map, its rewards, whether it needs every path or just one, and whether it stays secret until it opens.
  - **Battle**: the computer opponent and its deck, who begins, a deck the player must use, a **scenario** to start from instead of a fresh deal, what each win pays, and whether trying again after a loss costs something, in any of your currencies.
  - **Conversation**: who says what, with portraits.
  - **Reward**: cards, packs, currency, titles or looks. Players can get all of them or pick some.
  - **Card pack**: a reward with a card pack in it, which players open right on the map. It can be a **Campaign only** pack.
  - **Shop**: one of your shops.
  - **Choice**: up to six answers. Draw a path from the choice and say which answer opens it.
- **Design its screen** opens a designer for what players see at a stop: start from a ready-made look, then add pictures, animated scenery such as swaying grass, texts and movement, and drag everything into place. A stop without a design borrows the look of the map.
- **Map picture**: the map's own background, scenery and movement.
- **Settings and deck**: the campaign's name and picture, how paths look, and whether it has **a deck of its own**. With one, players start with the deck you choose and build it only from cards they find in the campaign.
- **Test**: play the campaign from the start or from any stop. Nothing you do there changes the project.

Under **Shops**, make shops that sell single cards, packs and looks. Tick **Campaign shop** to open a shop only at the stops of one campaign; any other shop opens with a button on a front end screen. In a campaign with its own deck, each card can stay in the campaign or also join the player's collection. Tick **Found only in campaigns** at a card to keep it out of everything else: it is never in packs and cannot be crafted.

In the published game, players find **Campaigns** next to Play and Decks. Their progress is kept when you publish an update. Full detail: [campaigns.md](campaigns.md).

### Runs

A run is a row of fights with a deck that grows on the way. On the **Campaigns** page, click **Add a run**, then:

- **Decks to start with**: the player picks one of these.
- **Opponents**: who can turn up, and from which fight to which. A **boss** comes before everyone else in its fights. The strip on top shows who can turn up in each fight. A fight can start from a saved **scenario**.
- **Cards to take**: how many cards to choose from after a win, and which ones. Give rare cards lower odds, or offer strong ones only after a few wins.
- **Upgrades**: each helps the player until the run ends, with extra resources and cards, or with a card whose abilities work all match long without being played. Build that card like any other, with the ability editor.
- **Between fights**: whether the player may remove a card instead of taking one, and whether Health (or another resource) carries over from fight to fight, with rest stops that give some back.
- **Prizes**: for how many wins the player gets what. Cards and upgrades from the run stay in the run.
- **Look**: scenery, pictures and movement behind it all.
- **Test**: play it from any fight. **Count as won** goes on without playing.

In the published game, players find **Runs** next to Play and Decks. One loss ends a run. They play one run at a time and can leave it and go on later; leaving a fight does not deal a better hand. Full detail: [runs.md](runs.md).

### Sharing decks

**Export** writes a `.cfdeck` file; **Import deck** reads one. Cards are matched by id, then by name, so a deck can move between two copies of the same game.

More detail: [decks.md](decks.md).

---

## 14. Testing on the test bench

The **Test bench** is where you play both sides of a match yourself to try out your cards and rules. Everything works offline, with no second player.

1. In a game with several formats, pick the **Format** to play. Then pick a saved deck for Player 1 and one for Player 2. In leader games the bench shows each deck's leader.
2. Optionally set a **seed** (the same seed gives the same shuffles, so you can replay a situation) and who goes first.
3. Tick **Allow decks that break the rules (testing)** if you want to try an unfinished deck.
4. Optionally let the **computer** play a side ("Player 2 is played by: Computer (Normal)"), or both sides to watch two computers play your game. See [ai.md](ai.md).
5. Click **Start match**.

During the match:

- **Acting as** picks which player your clicks act for. **Switch side** flips it, and **Follow the turn** switches automatically to whoever must act.
- **See everything** shows both hands and every deck. **See as Player N** shows exactly what that player would see, so you can check that hidden information stays hidden.
- Click a card to see it larger with its changed values, and to **Play** it, use its abilities, or use the developer tools: move it to any zone or set a value.
- Resources and pools have − and + buttons. Decks have **Draw** and **Shuffle**.
- When a choice is needed (targets, "you may", "choose one"), it appears above the table.
- **Waiting to resolve** shows the stack, and the **log** lists every event.
- **Restart** replays the same decks and seed on the project as it is now, so after you fix a card you can try again immediately. **New match** goes back to deck selection.
- **Undo** takes back the last action (Ctrl+Z), and **Redo** plays it again (Ctrl+Y). Undo goes back one action at a time, all the way to the start of the match. Doing something new after an undo forgets what was undone.
- **History** lists every action so far. Click one, drag the slider or use ◀ ▶ to **look back**: the board shows exactly how the match was after that step, in whichever view you picked. Nothing can be done while looking back; **Back to now** returns, and **Continue from here** undoes everything after that step so you can try something else.
- **Save replay** keeps the whole match (decks, seed and every action) under a name. After **New match**, the setup lists **Saved replays**: **Watch** plays one like a video (see [Replay theater](#replay-theater)), and **Open on the bench** opens it at its first step, to step through with the History. A replay plays on the project as it is now, so it also shows what your card changes do to an old match; if a step no longer works, it stops there and says why. You can keep playing from any step.

A computer player moves on its own, and a status line shows its last move. **Pause the computer** stops it so you can look at the board or act for it. **What the computer read from the rules** lists the goals and card stats it found, which is a quick way to check that your win conditions and state checks say what you meant. In developer test matches the status line also shows **Also weighed**: up to three other moves the computer considered and how much worse each looked, so you can see how it reads your cards.

If a card uses a custom effect that cannot run, the bench lists it at the top.

### Help while you play

These work on the test bench and at the game table in Game Studio. **Match help** in the bar turns each kind on or off; your choice is kept on this computer. Players of a published game have the same switches.

- **What can be played**: cards that can be played, or have an ability that can be used right now, glow. On the test bench with **See everything** on, it shows what the player who must act can do. In a card's details, abilities that can be used now are outlined.
- **Arrows**: a red arrow runs from an attacker or an ability to each card or player it targets, a blue one from a blocker to the attacker, and a dashed yellow one to the cards you are picking. When something happens at once, its arrow shows for a moment.
- **Keywords and numbers explained**: rest the pointer on a card to see, beside it, what each of its keywords means (its reminder text, or its description when it has none) and how each changed number was reached, such as "2 printed, +1 from Tide Warden until the end of the turn, −2 damage from Fireball". The card details panel shows the same. A card you may not see is never named.
- **Suggest a move** asks the computer what it would do in the player's place, with a short reason, and marks the cards it means. **Do it** plays the move; nothing happens until you press it. The coach knows only what that player can see. Published games have this button only when you tick **Let players of the published game ask the computer to suggest a move** in Game setup > Rules > Table > Battle screen.

### Playtest notes

Press **N** during a match (or **Add note**) to write a note about this exact moment, such as "this card came down too early". The computer and the decision timer wait while you write; Ctrl+Enter saves. **Playtest notes** lists them: click one on the test bench to see the board as it was then, and **Back to now** to return.

The first note saves the match as a replay, and the notes stay with it. After **New match**, **Saved replays** shows how many notes each replay has; press **Open on the bench** to go through them again. Notes made at the game table are kept the same way: open their replay on the test bench. Notes are for you: a published game does not have them.

### Match recap

When a match is over, press **Match recap** on the test bench, in Game Studio or in a published game. It shows:

- **Turning point**: the round in which the winner took the lead for good, or pulled furthest ahead, with what happened in it. A match with no clear swing has none.
- A chart of the resources, starting with the ones that decide the match, such as Health. Point at it to read a turn's amounts, or open **Show the numbers**.
- **Cards that did the most**: damage to players, cards defeated, cards drawn, and resources taken or given.
- **Turn by turn**: what each player played, attacked with and lost. On the test bench, **Show the board** goes to the end of that turn.

### Replay theater

Watch a match like a video, on your game's own table with its animations, sounds and music. Press **Watch the replay** when a match is over on the test bench or in Game Studio, or **Watch** beside a saved replay.

- **Play** and **Pause** (or Space), and a speed from ½× to 4×.
- Drag the bar, use **Previous turn** and **Next turn**, or pick a turn under **Go to**. ◂ and ▸ (or the arrow keys) go one step at a time.
- Pick whose side you see, or tick **Show every hand**.

Watching changes nothing: a match still running on the test bench stays as it is.

**In your published game**, tick **Let players of the published game watch their last matches again** in the Table designer's battle settings. Homebrew Player then has a **Replays** screen (or a front end button that opens Replays) with the player's last 20 matches. **Keep** holds on to a match when newer ones push out the old. **Share, with both hands** saves a `.cfreplay` file for a friend. It shows both players' hands, and the friend needs the same version of the game: with another version, Homebrew Player says so instead of showing a match that never happened. Puzzles are not kept.

### Scenarios

A **scenario** is a board you set up by hand, so you can test a card on exactly the board you care about without playing up to it. Open **Scenarios** in the sidebar and press **New scenario**, or play on the test bench and press **Save as scenario** to keep the board on the screen (also while looking back at an earlier step).

In the editor:

- Say which turn it is, whose turn, and the phase the match starts in. Inside a phase, everything that happens at its start is already done. **At the start of the turn** lets the turn begin as usual, with its draw, resources and abilities.
- Type each player's resources. A box left empty keeps the game's starting amount.
- Press **Add cards** in a zone. Click a placed card to change it: how many, tapped or face down, damaged or changed values, counters, what it is attached to, and who owns and controls it.
- Choose a saved deck for a player, leave it open to pick one when the match starts, or place cards in the deck zone to decide what is drawn: the first card is on top. **Also draws** gives a player that many random cards from the deck.

Placing a card does not play it, so its "when played" abilities do not go off. Its ongoing abilities work at once.

In a game with match states you choose what each one starts as, and a market opens as usual unless you place cards in its row or its common deck yourself. In a game with lanes or a grid, click a placed card and choose the space it **Stands on**; without a choice it takes the first free one. With the combat system, tick **Came into play this turn** for a card that should not be able to attack yet. While an ability still has something to do later, a match cannot be saved as a scenario; save it once that has happened.

**Test it** starts a match on the test bench. The test bench and Game Studio also have a **Start from** choice. A match keeps its own copy of the board, so its replay still works after you change or delete the scenario. A battle in a campaign and a fight in a run can start from a scenario too, with the decks chosen there. Publishing a game includes only the scenarios such fights use, puzzles and tutorials; the others stay yours alone. They can be added to an addon by ticking them, together with the cards they use.

### Puzzles

A **puzzle** is a scenario your players solve: win before this turn ends. Open a scenario and tick **Players solve this board** under **Puzzle**.

- The player whose turn it is solves the puzzle, and the computer plays the others. The notes become the text the player reads, and you can add a **hint** that shows only when the player asks for it.
- Everyone meets the same board, so a puzzle uses no saved decks: only the cards you place are in the decks. Coin flips, shuffles and other luck fall the same way every time.
- **Check it can be solved** lets Homebrew look for a way to win that works whatever the other player answers, and shows it move by move. It says so when it finds none, or when it runs out of time on a very full board. If you know a way it missed, press **Play it**, win, and press **Use this as the solution**.
- **Watch the solution** plays the moves on the test bench.

The Scenarios list shows how each puzzle stands. When a later change to the game breaks a solution, it says **Solution no longer works**: check the puzzle again.

Puzzles come with the published game. Players find them under **Puzzles** in Homebrew Player (or behind a front end button that opens Puzzles) and solve them in the order of your Scenarios list: each one opens when the one before it is solved. That is why a game can only be published when all its puzzles have a working solution. Puzzles earn no packs or currency.

### Tutorials

A **tutorial** is a scenario that teaches your game step by step. Open a scenario and tick **Teach new players the game on this board, step by step**. The learner is Player 1, and the computer plays the others.

1. Place both decks in the order you want, or press **Fill the decks from saved decks** to shuffle them once and keep that order. Everyone who plays the tutorial sees the same cards.
2. Press **Record the steps** and play the match on the test bench. Player 1's moves become the steps, and the other side's moves become what the opponent does. **Undo** takes a move back. Press **Use these moves as the steps** when you are done.
3. Write a message for each step. A step can also be only a message, which goes on when the player presses **Next**. The message points at what its move uses, or at the card, zone, player or button you pick.
4. Press **Check every step**. Homebrew plays the whole tutorial and says at which step it stops, if it does. Check again after changing cards or rules.

During a step the player can do only what it asks. Tick **Free play until then** on a step to let them do anything they like until they make that move. The opponent follows its moves turn by turn; a move that is not possible is left out, and in a turn without any it plays normally. After the last step the player can finish the match.

In a game with lanes, a grid or the combat system, steps can also ask for a space to play a card to, and for attacks and blocks.

Recording again keeps your messages for as long as you make the same moves. A board is a puzzle or a tutorial, not both.

Tutorials come with the published game. Homebrew Player offers the first one once to a new player, who can skip it. All of them stay under **Tutorial** in the menu, or behind a front end button that opens the tutorial.

### Tester feedback

Let friends try your game before it is finished, and get their remarks together with a replay of what happened.

1. On the **Publish** screen, tick **This is a version for testers** and publish. Send the game to your testers as usual.
2. A tester version shows a **Report** button in the corner. The tester writes what happened and saves a report file, with a replay of the match they are in or have just finished. Nothing is sent by itself: they send you the file, by email or chat for example.
3. Open **Tester reports** and press **Add reports**. **Watch** opens the match on the test bench at the moment the report was written, with the tester's note beside it. Step back from there to see how it came about. If you changed the game since, the match may go differently, and Homebrew says so.

Mark a report as **Done** once you have dealt with it. A report holds the note, the name the tester typed, the game's version, and the match with both players' decks and names.

Remember to turn the option off for the final version, and give that a higher version number so testers can update to it.

### Card tests

A **card test** remembers what a card should do, so you notice when a later change breaks it. Play the card on the test bench, or start from a scenario, until it has done what it should, then press **Save as card test**. Say in the name what should happen, and choose the first move that belongs to the test. Everything before that move is kept as a ready board, so tests stay short.

Homebrew plays every test again by itself after each change to your cards, abilities or rules. When one ends differently, a message appears and **Card tests** in the sidebar shows a number. The screen lists what changed in words, such as "Tide Warden (Player 2) has Health 9, not 4." Then:

- Fix the card, and the test turns good again by itself.
- Or press **Accept new result** when the change was what you wanted.
- **Watch** opens the test on the test bench, to go through it move by move.

A test compares the turn and phase, each player's resources, where every card is, and the values, counters, keywords and state of the cards in play. Renaming a card or adding a field to a card type does not count as a change. If a move is no longer allowed, the test says which one and why.

Turn off **Run after every change** to run tests only with **Run all now**. After editing a custom effect's files outside Homebrew, press **Run all now**. Card tests are kept in your project and are never part of a published game or an addon.

### Computer opponents of your own

**AI Opponents** in the sidebar is where you design computer opponents for your game. The list starts with the built-in **Easy** and **Normal** levels; **Copy** (or **New opponent**) makes an opponent of your own that starts from one of them. Your opponents can be edited, duplicated, deleted, and moved up or down (the order players see them in).

Quick ways to a new opponent:

- **New opponent** can start from a built-in level, from a ready-made style (such as Rusher, Defender or Beginner), or from any opponent of this game.
- **Save as new**, in the editor, keeps the opponent as it was saved and puts what you see into a new one. Use it to try a stronger or milder version.
- **Copy from another project** brings opponents over from another project on this computer. The resources, zones, cards and decks they refer to are found by name in this game. What this game does not have is left out, and Homebrew lists it.

The editor has these sections (only Identity, Winning and Goals start open; click a section's title to open it). Anything you leave alone comes from the base skill.

- **Identity**: the name and description players see, and **Hide from players** (only the test bench lists a hidden opponent).
- **Base skill**: Easy or Normal.
- **Winning**: play to win; play for its own goals but take a win when it's there; ignore the win; or avoid winning (for tutorials and sparring partners). **Avoid losing** keeps it defending, and you can say how much the win matters next to its own goals.
- **Goals**: the goals it read from your rules (each can be made more or less important, or turned off), and goals of its own, such as "Reach 30 Health", "Keep the opponent's Health at or below 10" or "Have 3 Units in its Field", optionally only between certain rounds.
- **Staged goals**: a target that rises over the match, such as 30 Health by round 5 and then 100 by round 20, with what to do if a checkpoint is missed and after the last one (including switching to playing to win).
- **Mistakes**: how often it picks a weaker move and how much weaker, fewer when losing, and never a mistake that throws the game away.
- **Handicaps**: extra resources, element pool and cards at the start and on each of its turns (optionally from a later round).
- **Boss battle**: makes it a boss with phases. See [Boss battles](#boss-battles).
- **Deck**: let the player choose its deck (with an optional suggested deck), or always play one deck.
- **Play style**: sliders for aggression, caution, card hoarding, life value, board value, pressure, risk appetite and focus (with three or more players). A slider you haven't touched follows the base skill; **Reset to base skill** puts it back.
- **Thinking**: how many of its own moves it plans in a row, how many options it compares, whether it thinks about your reply, and the most seconds per move.
- **Opening hand**: when it takes a mulligan, how many cards that cost nothing (such as lands) a good hand holds, and cards that make it always keep a hand.
- **Responses**: whether it plays response cards never, only when clearly good, or whenever worthwhile, and how much it saves them for your turn.
- **Card preferences**: favorite cards it plays eagerly and avoided cards it plays only when it must (or never), picked by card type, element, keyword or one by one.
- **Pacing and talk**: how long it pauses between moves (looks only), and **talk lines**: rules such as "when one of its Fire cards is destroyed, say *The flame endures!*". Each rule has a trigger (the match starts, its turn starts, it wins or loses, a card is played, destroyed or moved to a zone, or a stat goes past a value), several lines it picks from, a chance to speak and a wait before it speaks again. It only reacts to what its seat can see. Its lines appear in a speech bubble at the table and in the match log.

The panel on the right, **How it plays**, sums up the opponent in words as you change it and lists anything that looks wrong, such as a checkpoint above a resource's maximum or a deck that no longer exists. Changes are kept until you press **Save**.

**Try it out**, under the summary, tests the saved opponent. Pick its deck, the other side's deck and who it plays against, then:

- **Watch a match**: a test bench match of it against the computer, with the thinking panel open. The panel shows how each staged goal stands (on track, behind, met).
- **Play against it**: a normal match against it in Game Studio.
- **Quick check**: 10 fast matches in the background. It reports how many it won and how long they lasted, and how often each of its goals was met. A goal it never meets may need cards its deck doesn't have, or a lower target.

**Why it lost**: after a developer test match, a computer that lost says why under "Match over": how it lost, whether it meant to (an opponent set to avoid winning), the round it fell behind and what happened then, its deliberate mistakes, whether its draws were unlucky (too many or too few free cards), and whether its deck's element was weak against the winner's. A small line shows its standing round by round.

To play against one, pick it under **Player 2 is played by** in Game Studio, or for either seat on the test bench. Picking an opponent that always plays one deck switches that seat to its deck; a suggested deck is picked for you, and you can change it.

---

### Boss battles

A boss is a computer opponent that is stronger than a player and changes as the fight goes on. Open an opponent in **AI Opponents**, open **Boss battle**, and turn on **This opponent is a boss**.

- **It is beaten by losing its** resource, such as Health. Your rules need a win condition for running out of it; the summary on the right says so when they do not have one.
- **It starts with** its own amount, which can be more than the game normally allows a player. Healing can bring it back up to that amount, never past it. Leave it empty to start like any player.
- **For each player beyond the first** makes the boss stronger when more people fight it: more of its resource, more cards at the start and more cards each turn.
  A boss that draws more cards also runs out of its deck sooner, so give it a larger deck if your game is lost with an empty one.
- **Players who fight it together** says how they take turns: one turn together and then the boss, or turns of their own with a turn of the boss after each. A game with [teams](#teams) keeps the turns its teams have unless you choose here.
- **Abilities it always has** work all match long without a card. "You" is the boss, and "your turn" is its turn.
- **Phases** begin when the boss has fallen to a share of its starting amount, or to an amount. Each begins once, in order, even if the boss is healed again. A phase can say a line, draw cards, bring cards into play for free, change how the boss plays, and give it more abilities. What a phase changes stays for the rest of the fight. A hit that ends the match begins no phase.

Its deck, extra resources, extra cards each turn and other talk lines are set in the rest of the editor, as for any opponent.

**One to three players** can fight a boss on one device, whatever number of players the game is made for. Choose the boss as the computer opponent on the start screen and set **Players against the boss**; each player after the first gets a deck of their own to pick, and can also be played by the computer. They are one team: they win together when the boss falls, and lose when all of them are out. If your game has teams, what a team shares there (such as Health) is shared here too. A scenario made for fewer players still works, and the others start from their decks.

At the table, a bar shows how much of the boss is left, with a mark where each phase begins and the name of the phase it is in. Boss battles work in the test bench, Game Studio and a published game, wherever you can choose the computer opponent. Starting a match from a scenario works too: the boss begins with what the board gives it, and its phases count from there.

## 15. The table designer

By default the game table places zones automatically by their role: hands at each player's edge, decks and discard piles in a side column, play areas in the middle. To design your own table, open **Game setup > Rules**, open the **Table** section and click **Open the table designer**.

The canvas is the real game table, drawing a sample match with your own zones and cards.

**On a Realms table** you edit the table as it is. Rest the pointer on it to see its pieces: each zone on both sides, the two players, the turn and buttons, the menu, the log button and the boss bar. Drag a piece to move it, or its corner to resize it, and what is inside grows or shrinks to fit. A player's box that is wide and low shows them in a line. Pieces you leave alone keep their usual place, and **Back to its usual place** undoes a move. **Same place on the other side** copies a zone's box to your opponent's half. **Start from** offers the usual places, a mirrored table and one with a large play area. You can add images, text and shapes behind the cards. The whole match still fits one screen, and the log still folds away.

**On a designed table** you place everything yourself:

- **Start from** a preset: Classic, Wide arena or Compact. A preset places every zone, adds a playmat for each side and a player info box.
- **Zones**: drag a zone to move it and its corner to resize, or type exact positions. Each zone can show its cards as a pile, a row or a fan, and has its own card height, label, frame color, outline, rounding and opacity.
- **The other player's side** mirrors yours unless you choose **Designed separately**.
- **Layers**: images, text and shapes drawn under the zones, such as a playmat or a logo. **Repeat on the other player's side** draws a layer again for the opponent.
- **Player info** (names and resources) can be placed on the table.
- **Side panel** puts card details, choices and the log on the right or left.
- Snap to a grid, undo and redo, **Discard changes**, **Save table**.

Positions are percentages of a 16:9 table, so the design looks the same on any screen. Back in Rules > Table, choose **Designed layout** to use it.

- **Frame image**: a zone can use an image as its frame, stretched or as a nine-slice frame whose corners keep their size (**Edge size** sets how much of the image is the edge).
- **Turn bar, buttons and hands** (Rules > Table): colors for the turn bar, buttons and player info, an image for buttons, and a color or image behind each hand.
- **Table looks**: extra table designs made in the Front End tab. Players pick one in the game's Settings screen.

---

## 16. Playing in Game Studio

**Game Studio** plays your game the way players will, on the table you designed.

- **Two players, one device**: a normal match. Each player only ever receives their own view from the engine. When it is the other player's turn to act, the screen shows **Pass the device to Player N**, and nothing private is shown until that player presses **I'm Player N, show my cards**.
- **Against the computer**: set **Player 2 is played by** to Computer (Easy or Normal), or to one of the game's own opponents from [AI Opponents](#computer-opponents-of-your-own). You keep the device, the computer takes its turns on its own, and it sees only what a player would. It plays your game by reading your rules: your win conditions become its goals, your state checks tell it which stat keeps a card alive, and card costs tell it what cards are worth. Easy plays loosely, and Normal plans its turn like a careful person and expects your blocks. (Saved choices of Medium or Hard from earlier versions are Normal now.) Details: [ai.md](ai.md).
- **Developer testing**: the same table with every test bench tool (the computer can play Player 2 here too).

In a game with several formats, pick the **Format** first: the decks offered are the ones built for it.

Drag a card from your hand onto a zone to play it (with a mouse, a pen or a finger; press Escape to cancel), or click it for the full details panel. A card that has to go on top of another card, is paid by giving up cards, or gives up materials asks for those picks when you drop it, offering only the cards the match accepts. The turn bar shows the phases, **Next phase**, **End turn**, **Concede**, **Restart** and **New match**. A match is saved after every action, so you can close Homebrew and resume it later. The highlights, arrows, explanations, suggested moves and notes from [Help while you play](#help-while-you-play) work here too.

---

## 17. Addons: sharing parts of a game

An **addon** is one `.cfaddon` file that sets up a game, or adds to one: card types, elements, resources, keywords, requirements, rarities, templates, rules, the art they use, custom Lua effects and optional sample cards. Use addons to share a game system with another creator, or to split a big game into a core and expansion packs.

There are two kinds:

- a **game** addon brings rules and can start a new project;
- a **pack** adds items to an existing game and may not bring rules.

### Installing

**Addons > Install addon…**, choose the file, and the wizard walks through:

1. **Details**: what the addon contains, its author and what its scripts may do.
2. **Choices**: for each item whose name you already use, **Rename** (the default, for example "Fire (Five Realms)"), **Use existing** or **Replace**. Your own rules are kept unless you choose to replace them. Sample cards are off unless you tick them.
3. **Preview**: exactly what will happen.
4. **Install**. A backup is made first, and if anything fails nothing is installed.

### Updating and removing

Every installed item remembers which addon it came from. **Update…** with a newer file compares three versions of each item: as installed, as you have it now, and as the new version has it. Items you changed keep your changes by default; when both sides changed something, you choose. Updated templates arrive as new versions, so cards only change when you review the update.

**Remove…** shows what will be removed and what will be kept (anything you changed, or anything still in use).

### Exporting your own

**Addons > Export as addon…** turns any project into an addon:

1. Give it an id like `yourname.game-name` (fixed after the first export, so updates can be matched), a name, a version and a kind.
2. Choose what goes in. Everything a chosen item needs is added automatically, and the screen says why.
3. Homebrew builds the file, then checks it exactly as someone installing it would, before writing anything.

### The addon library

`Documents\CardForge\Addons\` is a shelf for `.cfaddon` files. **Addons > Library** lists them with their status and offers **Install** or **Update to this**. When an addon depends on another addon, Homebrew installs the dependency from the library first.

Addons carry data and sandboxed Lua only. Nothing in an addon can read your files, use the network or run programs.

More detail: [addons.md](addons.md).

---

### The creator assistant (a plugin)

Plugins are bigger features you add to Homebrew yourself. They are made and
signed by Homebrew's makers; install one under Settings, Plugins, **Install a
plugin…**. The creator assistant also needs its language model: click
**Download** beside it (2.6 GB). You can stop and go on later.

Open a card, and under Abilities click **From text…**. The assistant reads what
the card says and shows each sentence with the ability it suggests in words.
It knows moments and effects, and also conditions ("if you control three
Elves", "while", "unless", "otherwise", "instead"), choices ("choose one", "you
may pay 2 Fire to…"), searching or looking at the top of your deck, and amounts
that count something ("for each Bird you control").
Tick the ones that are right and click **Add ability**. A warning under one
means: compare it with your text first. What it can't make it says, and you
build that one yourself. It works offline, and your cards are not sent anywhere.

## 18. Publishing a finished game

**Publish** turns your project into a signed, read-only `.cfgame` file that people play with **Homebrew Player**, without the editor. You keep editing your project and publish again for each new version.

### Before your first publish

The first time, enter a **publisher name** (your name or studio) and click **Make my publisher key**. The name is shown in your games and can be changed later; the key cannot. The key is how players' copies know an update really comes from you.

**Back up your key** with **Back up key…** and keep the `.cfkey` file somewhere safe. The Publish screen warns until you do. If you lose the key, you cannot publish updates to your games under the same identity. **Restore from a backup…** puts the key on a new computer.

### Publishing

1. Open **Publish**.
2. Set the game's **name**, **version** (like `1.0.0`, higher each time), description and optional **cover** image.
3. Choose how players get decks:
   - **Players use the premade decks below**: pick the decks that ship with the game.
   - **Players build their own decks** in the Player, using your deck rules.
4. The screen checks everything live: the setup has no broken references, every card uses its template's latest published version, every premade deck follows the rules, every custom effect can run. Fix anything it lists.
5. Under **What's new**, write a few words for this version, and look at which cards are new or changed since you last published. Untick **Show players which cards are new or changed** to keep that to yourself.
6. Write your [terms for players](#terms-for-players) if the check says they are missing.
7. Click **Publish to the project's exports folder**, or **Publish to…** to choose where the file goes.

A published game contains only the published parts: draft templates, trashed cards, backups and unused art are left out.

**Standalone game.** A `.cfgame` file on its own needs Homebrew Player to open it. To give people something they can just run, use the **Standalone game** section at the bottom of Publish: **Pack the version just published…** (or **Pack a published game…** for an older file) saves `YourGame-1.0.0-windows.zip`. Inside is `YourGame.exe` with the game. Friends unzip it and run the program: no installer, no Homebrew, no internet. Their decks are kept when they unzip a newer version, and a newer zip is accepted only if you signed it.

**What a signature does and does not do.** It proves who made the file and that nobody changed it. It does not hide the contents: someone determined can still look at the card data and art inside.

More detail: [publishing.md](publishing.md).

### Terms for players

Your game is yours, so the agreement about it is between you and your players. **Player terms** (under Publish) is where you write it. A game can't be published without.

1. Fill in your name or company, how players reach you and your state or country, and click **Write the sample**.
2. Change the text until it fits your game. The right side shows it as players see it.
3. Click **Save**. The terms go out with the next version you publish.

Players first accept the terms of Homebrew Player, once, and then yours before your game opens. They are asked again only when you change the text. In the game they find both under **Terms**, or in its settings.

The sample is a starting point, not legal advice. If you sell anything, have a lawyer read your terms.

### Live updates

**Live updates** (under Publish) sends new versions, news and events to players who already have your game. The files sit at a web address of your own, and the game looks there. A free web host is enough; **How do I set this up?** on the screen has the steps for Cloudflare Pages, Netlify, a git repository and your own web site.

**Set it up once:**

1. Choose a host and click **Make a starter folder**, because a host wants something to upload before it gives you an address.
2. Enter the address and switch live updates on.
3. Publish a new version and give it to your players by hand. Copies you gave out before do not know the address.

**For every update:**

1. Publish the new version as usual. News and switches alone need no new version.
2. Click **Make the update files**, then **Open the folder**.
3. Upload everything in `upload-this-folder`. `HOW TO UPLOAD.txt` beside it repeats the steps. If your site is a folder or git repository on this computer, click **Choose the folder** once instead: Homebrew then puts the files there each time, and you only commit and push.
4. Click **Test my address**. Homebrew downloads the update the way a player's game does and says what is wrong, if anything.

**News** is shown to each player once. **Switch events and things for sale** turns an event, shop item, card pack or deck off, or on for certain days, without a new version. Players get news and switches with your next upload. **When the game checks** decides whether the game shows "Connecting to server" when it opens, whether it checks again before online matches and when a shop opens, and whether online matches need the newest version. **Design the loading screen** opens how "Connecting to server" looks.

**To switch live updates off**, clear the tick at your address. New versions no longer look for updates. For players who already have your game, make the update files once more and upload them: their games then stop showing news and switches and no longer wait for your address.

Each player is asked once before their game goes online and can say no. Without internet, or when your address is down, the game opens as always. To take back a bad version, publish the older content again with a higher version number.

A web address cannot check what a player owns: collections and coins stay on the player's computer. More detail: [live-updates.md](live-updates.md).

### Selling for real money

**Sales** (under Publish) sells things in your game for real money. Players pay you on a page of your own, get a code, and enter it in the game. Homebrew takes no share and never sees the money. It needs the **Purchases** addon, which you install under Settings, Plugins.

**You are the seller.** Taxes, refunds, and the rules on selling random items or selling to children are yours to look after, and only adults may sell. The page asks you to agree to that first.

**Set it up once:**

1. Make a free account at Cloudflare. Your store, a small service that checks codes, runs there.
2. Click **Open the token page**, then **Continue to summary** and **Create Token** at Cloudflare, and copy the token.
3. Paste it and click **Set up my store**. The token is used once and not saved.
4. Click **Save a backup…** and keep the file safe. Without it you can't make codes from another computer.
5. Enter the address of the page where players pay, such as your own shop.

**Sell something:**

1. In the **Shop**, open anything for sale, tick **Sell for real money** and enter the price. Anything can be sold: cards, decks, looks, currency, card packs and Unlock Packs.
2. On **Sales**, click **Make codes…** next to it, choose how many, and save the list. The codes are shown only once.
3. Put the codes into your shop so that it hands out one for each payment, or send them yourself.
4. Publish the game. Players need no addon; it comes with the game.

Keep the price the same as on your page: the game only shows it. Try one code yourself before you sell any.

**After a sale.** Find a code by its last four letters or your note under **Codes you made**. **Cancel** after a refund: the code stops working, and the game takes the goods back within a day of being opened online. **Allow a new computer** helps a player who changed theirs.

Players can look inside a game's file if they know how, so what you sell is not a secret. More detail: [purchases.md](purchases.md).

### A rulebook to print

**Rulebook** (under Share) writes your game's rulebook from its settings and keeps it up to date: how to win, building a deck, setting up, the turn, combat, kinds of cards, keywords and more. Rename, hide, move or rewrite any section, add your own, pick a color, fonts, paper size (also booklet pages) and a card whose parts are explained. Your own text is never replaced; a section is marked **Rules changed** when the game has moved on since you wrote it. Print it, save it as a PDF from the print window, or save it as a web page or text. Details: [game-setup.md](game-setup.md#rulebook).

---

## 19. Homebrew Player

Homebrew Player is a small separate program for playing published games. It has no editors and cannot open or change projects.

- **Library**: open a `.cfgame` file to add the game. The Player checks the signature first and refuses a file that was changed after it was published.
- **Updates**: opening a newer version of a game you have replaces it, but only if it is signed with the same publisher key. A file signed by someone else is refused.
- **What's new**: after an update the player sees once what changed: your notes, the new cards, and each changed card with its old and new values. The **What's new** section keeps the last updates. In a front end you designed, add a button that opens **What's new**.
- **Decks**: play with the game's premade decks, or build your own when the game allows it. Your decks are kept outside the game, so they survive updates.
- **Statistics**: the player's own record in the game: win rate by deck and opponent, longest winning streak, the cards they play most and their latest matches. It counts matches finished as Player 1, stays on the player's computer, and can be cleared. In a game with its own front end, add a button that opens **Statistics**.
- **Play**: the same table as Game Studio: two players on one device with the hand-over screen between turns, or one player against the computer (Easy or Normal).

A standalone game zip opens straight into its game: the program inside is Homebrew Player under your game's name. During a match only the table shows; **New match** brings back the Decks tab.

**Credits** lists everyone you credited in the project's Assets panel, with the cards they illustrated, and the license and source you wrote down. It appears by itself when the game credits anyone; in a front end you designed, give a button the **Credits** action.

### Designing what players see (Front End)

Everything players see around a match is under **Front end** in the menu on the left: **Front End**, **Events** with **Pop-ups**, **Shop**, **Rewards**, **Campaigns** and **Themes**. The **Front End** page decides which screens they are. Tick **Show this front end in Homebrew Player** and save; until then the Player shows its standard screens.

New games use the **Realms** template. Its screens draw themselves from your game:

- **Home** has your [pop-ups](#pop-ups), what is on right now, daily gifts and quests, a shortcut to the reward track and a big Play button.
- **Play** offers the campaign, a match against the computer and a match on one device. **Play online** hosts a match or joins one (see [Homebrew Player](#19-homebrew-player)). To let players fight an opponent of yours here, tick **Can be fought from Play, under Against the computer** at that opponent. If it has no deck of its own, the player picks one for it.
- **Decks**, **Packs**, **Shop**, **Events** and **Profile** show the player's cards and decks, their packs, everything for sale, everything that is on, and their icon, table, title and settings.

A **style** gives all these screens and the match table their colors, letters, buttons and pictures in one click: **Gilded** (gold on midnight blue), **Emberforge** (copper and coals), **Wildwood** (brass and forest green), **Frostbound** (silver and ice), **Moonveil** (violet night), **Signal** (science fiction) and **Sunny** (bright and round). Pick one under **Front End → Screens**. **Automatic**, which new games start with, goes with the element most of your cards have. **First look** is how these screens looked before there were styles; games you made earlier keep it until you pick another.

In a style, whatever has no picture yet still looks finished to players: packs get a painted wrapper, card backs an emblem, and cards a painting in the color of their element. Your own pictures and colors always take their place.

Under **Screens** you choose the picture behind each tab and which tabs players see; a tab your game has nothing for stays away by itself. The logo and the fonts are under **Theme**. **Use another template** switches to screens you design piece by piece:

- **Screens**: click **Templates** and pick a look and a layout to get a complete home screen and play screen, or add a screen of your own. Drag pieces from the strip above onto the screen: images, text, shapes, buttons, menus, the game's title, a card showcase, the player's profile and the collection. Drag to move, and pull any side or corner to resize; lines show when something is centered or level with the rest (hold Alt to place it freely). Double-click a text or button to type in it. When a part of your game has no button yet, such as a new campaign, the page offers to add one. Each button says what it does: open another screen, go back, play (with a choice of hotseat or the computer), decks, packs (every pack, or only some), a shop, a campaign, the collection, the profile, settings, credits or quit.
- **Loading screen**: what players see while your game connects to your web address ([live updates](#live-updates)). It follows your theme by itself. Here you can change its words, background, logo, colors, what moves and where it stands, and add tips that take turns; the preview shows it as you go. **Follow the theme again** undoes your changes.
- **Daily gifts**: the page where players take their daily gift, also with the Realms template. Pick a design to start from, then move, resize, recolor or remove anything on it, and add pictures, texts and buttons. Click the **Gift calendar** to choose how many days stand side by side, the words over each day and the colors of the boxes, and the **Take button** to change its words and look. **Show** switches between a day with a gift to take and one where it is taken. **Use Homebrew's own page** brings the standard page back.
- **Theme**: colors, fonts, background, logo and the look of buttons, including button images for normal, hover and pressed.
- **Menu bar**: an optional bar of buttons shown on every screen that asks for it.
- **Collection, profile and settings**: whether players can flip through **binders**, one for each set, with an empty pocket for every card they still miss (choose the pockets on a page, the order, the covers, and whether every version of a card gets its own pocket), how locked cards look in the collection, which avatars, card avatars, titles and favorite card players may pick, and which settings players can change.
- **Table looks**: extra table designs that players can choose between.
- **Movement**: under **Theme**, choose how screens change (fade, slide, zoom, wipe), a moving background, and something in the air: snow, rain, embers, falling leaves, petals, fireflies, bubbles or stars. Buttons can grow, lift, glow, wiggle or shine when pointed at, and bounce or flash when pressed. A screen can have its own background movement and its own way to open.
- **Animated scenery**: add swaying grass, trees, clouds, waves, flames or fog to a screen. Homebrew draws it, so you need no pictures; change its colors, how much there is and its speed.
- **Moving blocks**: every block has a **Movement** section: how it appears (and after how long), then how it keeps moving, such as swaying around its bottom edge. For your own art, an image can be a **sprite sheet** that plays its frames, or be drawn in **many copies** that each move at their own moment, like a field of your own grass. **Play movement** in the toolbar shows a screen appear again.
- **Preview as player** runs the whole front end with a test profile, without leaving CardForge.

The player's name, avatar, its outline, title and favorite card are kept outside the game, so they survive updates. Full detail: [front-end.md](front-end.md).

### Themes

The **Themes** page changes the look of the whole game with one click: menus, shops, campaign maps, pack opening and the table. Click a theme to see your own game in it, then **Use it everywhere**. Pictures, layouts and texts stay, and so do colors you chose by hand, unless you tick **Also change what I colored by hand**. Undo at the top of the window brings the old look back.

### Playing online

Two players can play from two computers, on one network or over the internet. There is no account and nothing to pay.

1. Open **Play online** and pick your deck.
2. One player presses **Open a lobby** and sends the invite code to the other. With **Show it on my network** on, the lobby also shows by itself on computers in the same network, and anyone there can join it.
3. The other player picks the lobby or pastes the code, and presses **Join**. If they don't have the game, or have another version, they can get it from the host. They see who published it before it is installed. Without any game, start at **Join a match…** in the library.

Each player sees the other's profile picture with its outline, in the lobby and during the match, and the sleeves, card back, deck box and playmat of the other's deck. Choose yours in your profile and under your decks before you open or join a lobby.

Both players need the same version of the game and of Homebrew Player. The match runs on the host's computer, so host for people you trust: a host with a changed app could look at the other hand. Afterwards each computer plays the match again and says whether the shuffles and moves were fair.

**Time limits.** Before opening a lobby, the host can open the line under the button to set a time for each turn or for the whole match. A player whose turn time runs out passes, and the third time in a row they lose. With a time for the whole match, whoever uses it up loses.

**Leaving and coming back.** A match is saved on both computers after every move. If the connection drops, the Player tries to get back by itself. You can also close it: open **Play online** in the same game later and press **Go on**. When the host leaves, the match pauses until they go on with it. If the other player has been gone longer than agreed (3 minutes unless the host chose otherwise), the host can claim the win or keep waiting. **Give it up** deletes a saved match.

**Playing over the internet** at the bottom of the page chooses how players on other networks reach you. The free public relays introduce the two computers and pass the match on when they can't reach each other directly. They see your internet address, but not the match, which is encrypted. You can enter a relay of your own, or choose **Not at all** to play on your own network or VPN only.

If a lobby can't be reached, check that the host's firewall lets Homebrew Player through.

---

## 20. Where your files live

| What | Where (Windows) |
| --- | --- |
| Projects | `Documents\CardForge\Projects\` |
| Custom Lua effects for every project | `Documents\CardForge\CustomEffects\` |
| Addon library | `Documents\CardForge\Addons\` |
| Your saved card frames | `Documents\CardForge\Frames\` |
| Settings and your publisher key | `%APPDATA%\com.cardforge.app\` |
| When you agreed to the terms of use | `%APPDATA%\com.cardforge.app\agreements` |
| Logs | `%LOCALAPPDATA%\com.cardforge.app\logs\` |
| Homebrew Player's games and players' decks (also for standalone games) | `%APPDATA%\com.cardforge.player\` |

All of these folders can be changed in **Settings > Folders**. Updating or uninstalling Homebrew never touches them. **Settings > About** shows the exact paths on your computer.

**Terms of use.** Homebrew asks you to agree to its terms of use before the first start, and again when they change. In short: your games are yours, you are responsible for them, and if you share or sell a game it needs [terms of your own](#terms-for-players) for its players. Homebrew keeps a signed record of what you agreed to on your computer and sends it to nobody; if the record is edited, Homebrew asks again. Read them again any time under **Settings > About > Terms of use**.

Inside a project folder, `assets\` holds artwork and fonts, `effects\` holds custom effects that travel with the project, `exports\` holds addons and published games you made, and `backups\` holds backups.

---

## 21. A checklist for a new game

1. **Projects > New project**. Keep the demo content while you learn, or start empty.
2. **Game setup > Rules**: zones and phases first, since much of the rest names them.
3. **Resources**, then **Elements** (with icons), then **Rarities**.
4. **Card types**, with their fields. Keep field keys short and stable (`attack`, `health`, `cost`, `text`).
5. **Templates**: one per card type, from a frame style. Publish them and set them as defaults.
6. **Keywords**, with behavior for the ones that do something.
7. **Summoning requirements**, if your game uses them.
8. **Rules**: drawing, win conditions, state checks (such as "health at or below 0 goes to the discard pile"), deck building, leader rule, responding, face-down play, element costs.
9. **Cards**, with abilities.
10. **Deck Builder**: at least two decks.
11. **Test bench**: play both sides, fix, **Restart**, repeat.
12. **Table designer** and **Game Studio** for the real feel.
13. **Publish** (back up your key), or **Export as addon** to share the system with other creators.
