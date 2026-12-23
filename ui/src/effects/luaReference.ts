// What a script can call, for the reference beside the Lua editor. The full
// description is docs/scripting.md.

export interface ReferenceEntry {
  /** Put into the code when clicked. */
  code: string;
  does: string;
}

export const LUA_REFERENCE: { title: string; entries: ReferenceEntry[] }[] = [
  {
    title: "What the effect is told",
    entries: [
      { code: "ctx.controller", does: "The player using it (0 is Player 1)" },
      { code: "ctx.targets", does: "The chosen cards and players" },
      { code: "ctx.source", does: "The card the ability is on" },
      { code: "ctx.trigger", does: "The card that set the ability off, if any" },
      { code: "params.amount", does: "A setting of the effect, by its key" },
    ],
  },
  {
    title: "Look at the game",
    entries: [
      { code: 'cardforge.game.count("hand", ctx.controller)', does: "How many cards a zone holds" },
      { code: 'cardforge.game.cards("field", ctx.controller)', does: "The cards in a zone, or nil if hidden" },
      { code: "cardforge.game.card(id)", does: "One card's details" },
      { code: 'cardforge.game.value(id, "field")', does: "One number of a card" },
      { code: "cardforge.game.hasKeyword(id, keyword)", does: "Whether a card has a keyword" },
      { code: "cardforge.game.resource(ctx.controller, resource)", does: "How much of a resource a player has" },
      { code: "cardforge.game.turn()", does: "The turn number" },
      { code: "cardforge.game.view()", does: "The whole board, as this player sees it" },
    ],
  },
  {
    title: "Change the game",
    entries: [
      { code: 'cardforge.actions.damage(ctx.targets, 1, { field = "health" })', does: "Deal damage" },
      { code: 'cardforge.actions.heal(ctx.targets, 1, { field = "health" })', does: "Heal" },
      { code: 'cardforge.actions.modify(ctx.targets, "field", 1, "endOfTurn")', does: "Add to a number" },
      { code: "cardforge.actions.draw(ctx.controller, 1)", does: "Draw cards" },
      { code: "cardforge.actions.gainResource(ctx.controller, resource, 1)", does: "Gain a resource" },
      { code: 'cardforge.actions.move(ctx.targets, "hand")', does: "Move cards to a zone" },
      { code: "cardforge.actions.destroy(ctx.targets)", does: "Destroy cards" },
      { code: 'cardforge.actions.counter(ctx.targets, "charge", 1)', does: "Put counters on cards" },
      { code: "cardforge.actions.createToken(ctx.controller, cardId, {})", does: "Create a copy of a project card" },
      { code: 'cardforge.actions.tap(ctx.targets, "tap")', does: "Tap or untap cards" },
    ],
  },
  {
    title: "Helpers",
    entries: [
      { code: 'cardforge.log("hello")', does: "Write a line in the match log and in the test run" },
      { code: "cardforge.random(1, 6)", does: "A random whole number" },
      { code: 'cardforge.state.get("uses")', does: "Something kept for the whole match" },
      { code: 'cardforge.state.set("uses", 1)', does: "Keep something for the whole match" },
    ],
  },
];
