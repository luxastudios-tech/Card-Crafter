// Teams and secret choices: set up in the rules, then a match of two against
// two on one device with a shared turn and a secret phase.
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";


async function snap(name) {
  const dir = process.env.E2E_SCREENSHOTS;
  if (!dir) return;
  fs.mkdirSync(dir, { recursive: true });
  await browser.saveScreenshot(path.join(dir, `${name}.png`));
}
const nav = (label) =>
  browser.waitUntil(
    async () => {
      try {
        await (await $(`nav[aria-label="Main"]`).$(`a=${label}`)).click();
        return true;
      } catch (e) {
        if (/stale/i.test(String(e))) return false;
        throw e;
      }
    },
    { timeoutMsg: `navigate to ${label}` },
  );
async function heading(text) {
  const h = await $(`h1=${text}`);
  await h.waitForDisplayed();
  return h;
}
async function call(cmd, args) {
  const r = await browser.executeAsync(
    (cmd, args, done) => window.__TAURI_INTERNALS__.invoke(cmd, args).then((r) => done({ ok: r }), (e) => done({ err: e })),
    cmd,
    args,
  );
  assert.ok(!r.err, `${cmd}: ${JSON.stringify(r.err)}`);
  return r.ok;
}
async function press(el) {
  await el.waitForExist();
  await el.scrollIntoView({ block: "center" });
  await browser.execute((e) => e.click(), el);
}
const view = async () => (await call("table_match_view", { viewer: dev })).view;
const command = async (player, cmd) => {
  const r = await call("table_match_command", { player, command: cmd, viewer: dev });
  assert.ok(!r.error, r.error);
  return r.view;
};
const cardsOf = (v, zone, owner) => v.zones.find((z) => z.zone === zone && z.owner === owner).cards ?? [];

/** Pick in a list, clear of the save bar that stays at the bottom. */
async function choose(label, value) {
  const list = await $(`select[aria-label="${label}"]`);
  await list.waitForExist();
  await list.scrollIntoView({ block: "center" });
  await list.selectByAttribute("value", value);
}
async function openRules() {
  await nav("Game setup");
  await heading("Game setup");
  await press(await $('button[role="tab"]=Rules'));
}
async function openSection(id) {
  const head = await $(`[data-section="${id}"] > button`);
  await head.waitForExist();
  if ((await head.getAttribute("aria-expanded")) !== "true") await press(head);
}
async function saveRules() {
  await press(await $("button=Save rules"));
  await browser.waitUntil(async () => !(await (await $("button=Save rules")).isEnabled()), { timeoutMsg: "rules saved" });
}
const seen = (player) => call("table_match_view", { viewer: { type: "player", player } });

/** Take the "pass the device" cover away, whenever it comes, until the panel for secret cards is there. */
const uncover = () =>
  browser.waitUntil(
    async () => {
      const show = await $("button*=show my cards");
      if (await show.isExisting()) {
        await press(show);
        return false;
      }
      return (await $('[role="region"][aria-label="Place cards in secret"]')).isDisplayed();
    },
    { timeoutMsg: "the table shows the panel for secret cards" },
  );

describe("Homebrew teams and secret choices", () => {
  before(async () => {
    await browser.setWindowSize(1500, 1000);
  });

  it("sets up teams and a secret phase in the rules", async () => {
    await heading("Welcome to Homebrew");
    await nav("Projects");
    await heading("Projects");
    await press(await $("button=New project"));
    const nameInput = await $('[role="dialog"] input');
    await nameInput.waitForDisplayed();
    await nameInput.setValue("Team Battle");
    await press(await (await $('[role="dialog"]')).$("button=Create project"));
    await heading("Team Battle");
    await openRules();
    await openSection("teams");
    await choose("Teams", "2v2");
    await choose("Team turns", "together");
    await (await $("label*=Name of team 1").$("input")).setValue("Red");
    await (await $('select[aria-label="Teams"]')).scrollIntoView();
    await snap("teams-rules");
    await openSection("turns");
    await press(await $("button=Add phase"));
    const { rules: before } = await call("get_setup");
    const name = `Phase ${before.phases.length + 1}`;
    await press(await $(`input[aria-label="${name}: everyone places cards in secret"]`));
    await choose(`${name}: cards placed`, "2");
    await choose(`${name}: order`, "attack");
    await (await $(`select[aria-label="${name}: order"]`)).scrollIntoView({ block: "center" });
    await snap("secret-rules");
    await saveRules();
    const { rules } = await call("get_setup");
    assert.deepEqual([rules.players, rules.teams.seats, rules.teams.turns, rules.teams.names], [4, [0, 1, 0, 1], "together", ["Red", ""]]);
    assert.deepEqual(rules.phases.at(-1).secret, { cards: 2, order: "attack" });
  });

  it("starts a match for four, where a team has its turn together", async () => {
    await nav("Game Studio");
    await heading("Play");
    for (const [i, deck] of ["Fire", "Earth", "Fire", "Earth"].entries()) {
      const list = await $(`select[aria-label="Player ${i + 1} deck"]`);
      await list.scrollIntoView({ block: "center" });
      await list.selectByVisibleText(`${deck} demo deck (75 cards)`);
    }
    await (await $('select[aria-label="Goes first"]')).selectByVisibleText("Player 1");
    await (await $('select[aria-label="Player 3 deck"]')).scrollIntoView({ block: "center" });
    await snap("teams-start");
    await press(await $("button=Start match"));
    await (await $(".game-table")).waitForDisplayed();
    await browser.pause(600);
    await snap("teams-table");
    const bar = await $('[role="toolbar"][aria-label="Turn"]');
    assert.match(await bar.getText(), /Red's turn, Player 1 acts/);
    // The teammate takes over, and the table asks to pass the device.
    await press(await $("button=Let Player 3 act"));
    await browser.waitUntil(async () => (await seen(0)).toAct === 2, { timeoutMsg: "the teammate acts" });
    await browser.pause(400);
    await snap("teams-pass-device");
    assert.match(await (await $(".game-table")).getText(), /Player 3/);
    await press(await $("button*=show my cards"));
    await browser.waitUntil(async () => /Red's turn, Player 3 acts/.test(await bar.getText()), { timeoutMsg: "the third player sees the table" });
  });

  it("lets everyone place cards in secret and shows them together", async () => {
    // Both teammates go through their phases until the secret one starts.
    for (let i = 0; i < 30; i++) {
      const v = await seen(0);
      if (v.view.secret) break;
      const r = await call("table_match_command", { player: v.toAct, command: { type: v.view.priority ? "pass" : "nextPhase" }, viewer: { type: "player", player: 0 } });
      assert.ok(!r.error, r.error);
    }
    assert.deepEqual((await seen(0)).view.secret.picking.length, 4);
    // Show the table again through the screen: the first player is asked for.
    await browser.execute(() => (window.location.hash = "#/cards"));
    await heading("Cards");
    await nav("Game Studio");
    await browser.pause(800);
    const placed = [];
    for (let i = 0; i < 4; i++) {
      await uncover();
      const panel = await $('[role="region"][aria-label="Place cards in secret"]');
      await panel.waitForDisplayed();
      const p = (await seen(0)).toAct;
      const mine = (await seen(p)).view;
      const card = mine.actions.play[0];
      if (card) {
        await call("table_match_command", { player: p, command: { type: "playCard", instance: card.instance, zone: card.zones[0] }, viewer: { type: "player", player: p } });
        placed.push(card.instance);
        for (const other of [0, 1, 2, 3].filter((q) => q !== p)) {
          const s = (await seen(other)).view.secret;
          assert.ok(!s.cards.includes(card.instance), "nobody else learns which card it is");
          assert.equal(s.placed[p], 1);
        }
        // Draw the screen again after the command sent past it.
        await browser.execute(() => (window.location.hash = "#/cards"));
        await heading("Cards");
        await nav("Game Studio");
        await browser.pause(600);
        await uncover();
        await (await $("button=I'm ready")).waitForExist();
        if (i === 0) await snap("secret-placing");
        await press(await $("button=I'm ready"));
      } else {
        await press(await $("button=Place nothing"));
      }
      await browser.waitUntil(async () => !(await seen(0)).view.secret?.picking.includes(p), { timeoutMsg: `Player ${p + 1} is ready` });
      await browser.pause(300);
      if (i === 0) await snap("secret-pass-device");
    }
    assert.ok(placed.length > 0, "somebody could place a card");
    const v = (await seen(0)).view;
    assert.equal(v.secret, undefined);
    assert.ok(v.log.some((l) => /Player \d shows /.test(l.text)), "the cards were shown");
    for (const id of placed) assert.ok(!v.zones.some((z) => z.zone === "hand" && z.cards?.some((c) => c.instance === id)), "the card left the hand");
    await snap("secret-shown");
  });
});
