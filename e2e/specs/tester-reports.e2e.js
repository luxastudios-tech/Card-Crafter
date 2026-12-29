// Tester reports: a report file is added to the project it is about, and its
// match opens on the test bench.
import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";

async function snap(name) {
  const dir = process.env.E2E_SCREENSHOTS;
  if (!dir) return;
  fs.mkdirSync(dir, { recursive: true });
  await browser.saveScreenshot(path.join(dir, `${name}.png`));
}
const press = async (el) => {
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
  return h;
}
const invoke = (cmd, args) =>
  browser.executeAsync(
    (cmd, args, done) => window.__TAURI_INTERNALS__.invoke(cmd, args).then((r) => done({ ok: r }), (e) => done({ err: e })),
    cmd,
    args,
  );
const dev = { type: "developer" };
const state = async () => (await invoke("test_match_view", { viewer: dev })).ok;
async function send(player, command) {
  const r = await invoke("test_match_command", { player, command, viewer: dev });
  assert.ok(r.ok && !r.ok.error, JSON.stringify(r.err ?? r.ok.error));
  return r.ok;
}
const all = (v) => v.view.zones.flatMap((z) => (z.cards ?? []).map((c) => ({ ...c, zone: z.zone })));
async function put(player, name, zone) {
  const c = all(await state()).find((x) => x.owner === player && x.name === name && ["deck", "hand"].includes(x.zone));
  assert.ok(c, `${name} in the deck or hand of Player ${player + 1}`);
  await send(player, { type: "moveCard", instance: c.instance, zone, owner: null, position: "top" });
  return c.instance;
}
const pick = async (label, text) => (await $(`select[aria-label="${label}"]`)).selectByVisibleText(text);

describe("Homebrew tester reports", () => {
  let project;

  before(async () => {
    await browser.setWindowSize(1500, 1000);
  });

  it("publishes a version for testers", async () => {
    await heading("Welcome to Homebrew");
    await nav("Projects");
    await heading("Projects");
    await press(await $("button=New project"));
    const nameInput = await $('[role="dialog"] input');
    await nameInput.waitForDisplayed();
    await nameInput.setValue("Tester Game");
    await press(await (await $('[role="dialog"]')).$("button=Create project"));
    await heading("Tester Game");
    project = (await invoke("current_project", {})).ok.summary.path;
    if (!(await invoke("publish_defaults", {})).ok) assert.fail("no publish defaults");
    await invoke("create_publisher_key", { name: "E2E Maker" });
    await invoke("save_player_terms", { text: "Be kind to each other." });
    await nav("Publish");
    await heading("Publish game");
    await press(await (await $("label*=This is a version for testers")).$("input"));
    await (await $("li*=this is a tester version")).waitForDisplayed();
    await press(await (await $("label*=Fire demo deck")).$("input"));
    await snap("publish-tester");
    const publish = await $("button=Publish to the project's exports folder");
    await publish.waitForEnabled();
    await press(publish);
    await browser.waitUntil(() => fs.existsSync(path.join(project, "publish.json")), { timeout: 60000 });
    await browser.waitUntil(() => JSON.parse(fs.readFileSync(path.join(project, "publish.json"), "utf8")).request.tester === true);
  });

  it("adds a report and watches its match", async () => {
    await nav("Test bench");
    await heading("Test bench");
    await pick("Player 1 deck", "Fire demo deck (75 cards)");
    await pick("Player 2 deck", "Earth demo deck (75 cards)");
    await press(await $("button=Start match"));
    await (await $('[aria-label="Match log"]')).waitForExist();
    await put(0, "Ember Scout", "field");
    const replay = (await invoke("save_test_replay", { name: "x" })).ok;
    const { record } = JSON.parse(fs.readFileSync(path.join(project, "matches", "replays", replay), "utf8"));
    await invoke("delete_test_replay", { file: replay });
    await invoke("end_test_match", {});
    const settings = JSON.parse(fs.readFileSync(path.join(project, "publish.json"), "utf8"));
    const file = path.join(os.tmpdir(), `e2e-${Date.now()}.cfreport`);
    const report = {
      format: "homebrew-report",
      formatVersion: 1,
      id: "e2e-1",
      gameId: settings.gameId,
      gameName: "Tester Game",
      gameVersion: settings.lastVersion,
      writtenAt: "2026-12-22T18:00:00Z",
      tester: "Kim",
      note: "The scout came out of nowhere.",
      match: { turn: 1, record, items: {}, outcomes: { turn: 9, activePlayer: 0, resources: [], pools: [], cards: {} } },
    };
    fs.writeFileSync(file, JSON.stringify(report));
    const added = await invoke("add_tester_report", { path: file });
    fs.rmSync(file);
    assert.ok(added.ok, JSON.stringify(added.err));
    await nav("Tester reports");
    await heading("Tester reports");
    const row = await $('li[aria-label="Report by Kim"]');
    await row.waitForDisplayed();
    await snap("tester-reports");
    await press(await row.$("button=Watch"));
    await heading("Test bench");
    await (await $("div*=this match goes differently now")).waitForDisplayed();
    await (await $("p*=Kim: The scout came out of nowhere.")).waitForDisplayed();
    assert.ok(all(await state()).some((c) => c.name === "Ember Scout" && c.zone === "field"));
    await snap("tester-report-watch");
  });
});
