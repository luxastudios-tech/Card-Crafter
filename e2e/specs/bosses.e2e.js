// Boss battles: make an opponent a boss with a phase in the editor, then
// fight it on the test bench until the phase begins.
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";

async function snap(name) {
  const dir = process.env.E2E_SCREENSHOTS;
  if (!dir) return;
  await browser.pause(500);
  fs.mkdirSync(dir, { recursive: true });
  await browser.saveScreenshot(path.join(dir, `${name}.png`));
}
const press = async (el) => {
  await el.waitForEnabled();
  await el.scrollIntoView({ block: "center" });
  await browser.execute((e) => e.click(), el);
};
const nav = (label) =>
  browser.waitUntil(
    async () => {
      try {
        await press(await $(`nav[aria-label="Main"]`).$(`a=${label}`));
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
}
const field = (label) => $(`[aria-label="${label}"]`);
// Fill a box the way React hears about it.
async function fill(label, value) {
  const f = await field(label);
  await f.waitForExist();
  await browser.execute(
    (el, v) => {
      Object.getOwnPropertyDescriptor(window.HTMLInputElement.prototype, "value").set.call(el, v);
      el.dispatchEvent(new Event("input", { bubbles: true }));
    },
    f,
    String(value),
  );
}
const invoke = (cmd, args) =>
  browser.executeAsync(
    (cmd, args, done) => window.__TAURI_INTERNALS__.invoke(cmd, args).then((r) => done({ ok: r }), (e) => done({ err: e })),
    cmd,
    args,
  );
const ok = async (cmd, args) => {
  const r = await invoke(cmd, args);
  assert.ok(!r.err, `${cmd}: ${JSON.stringify(r.err)}`);
  return r.ok;
};

describe("Boss battles", () => {
  let boss;
  let imp;

  before(async () => {
    await browser.setWindowSize(1500, 1000);
  });

  it("makes an opponent a boss with a phase", async () => {
    await heading("Welcome to Homebrew");
    await nav("Projects");
    await heading("Projects");
    await press(await $("button=New project"));
    const input = await $('[role="dialog"] input');
    await input.waitForDisplayed();
    await input.setValue("Boss Game");
    await press(await (await $('[role="dialog"]')).$("button=Create project"));
    await heading("Boss Game");
    await ok("add_demo_content", {});
    await ok("add_demo_decks", {});
    await nav("AI Opponents");
    await heading("AI Opponents");
    await press(await $("button=New opponent"));
    const name = await $('[role="dialog"] input');
    await name.setValue("Old King");
    await press(await $("button=Create and open"));
    await heading("Old King");
    await press(await $("summary*=Boss battle"));
    await press(await $("label=This opponent is a boss").$("input"));
    await fill("Boss starting Health", 40);
    await fill("Boss Health for each extra player", 15);
    await press(await $("button=Add phase"));
    await fill("Phase 1 name", "Angry");
    await fill("Phase 1 line", "Now I am angry!");
    await press(await $('button[aria-label="Add a card to Angry"]'));
    const pick = await field("Angry card 1");
    await pick.waitForExist();
    imp = await pick.getValue();
    await fill("Angry card 1 copies", 2);
    await (await field("Boss phase 1")).scrollIntoView({ block: "center" });
    await snap("boss-editor");
    await browser.waitUntil(async () => (await $("main").getText()).includes('Phase "Angry", at 50% of its Health'), { timeoutMsg: "the summary names the phase" });
    await press(await $("button=Save"));
    await (await $("div*=Saved.")).waitForDisplayed();
    boss = (await ok("get_setup", {})).aiOpponents.find((o) => o.name === "Old King");
    assert.equal(boss.data.boss.amount, 40);
    assert.deepEqual(boss.data.boss.phases[0].summon, [{ cardId: imp, count: 2 }]);
    const again = await ok("save_setup_item", { kind: "aiOpponent", item: { id: boss.id, name: boss.name, data: boss.data } });
    assert.deepEqual(again.data, boss.data);
  });

  it("shows the boss at the table and begins its phase", async () => {
    const decks = await ok("list_decks", {});
    const list = (d) => d.cards.flatMap((c) => Array(c.count).fill(c.cardId));
    const dev = { type: "developer" };
    let v = await ok("start_test_match", { setup: { decks: [list(decks[0]), list(decks[1])], seed: 7, firstPlayer: 0, developer: true, seats: [{ name: "Kim" }, {}], opponents: [null, boss.id] }, viewer: dev });
    const health = v.view.bosses[0].resource;
    const left = (x) => x.view.players[1].resources.find((r) => r.id === health).value;
    assert.equal(left(v), 40);
    v = await ok("test_match_command", { player: 0, command: { type: "adjustResource", player: 1, resource: health, amount: -20 }, viewer: dev });
    assert.equal(v.view.bosses[0].phase, 1);
    const brought = v.view.zones.filter((z) => z.owner === 1).flatMap((z) => z.cards ?? []).filter((c) => c.cardId === imp && c.token);
    assert.equal(brought.length, 2, "the phase brings in its cards");
    await nav("Test bench");
    const bar = await $('section[aria-label^="Boss: "]');
    await bar.waitForDisplayed();
    assert.match(await bar.getText(), /Angry/);
    assert.match(await bar.getText(), /20 of 40 Health/);
    await snap("boss-bench");
  });
});
