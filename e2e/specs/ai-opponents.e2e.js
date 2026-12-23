// AI Opponents: build a "Super Healer" opponent in its own section (staged
// Health goals and a head start), then pick it in the test bench and start
// a match against it.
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
const invoke = (cmd, args) =>
  browser.executeAsync(
    (cmd, args, done) => window.__TAURI_INTERNALS__.invoke(cmd, args).then((r) => done({ ok: r }), (e) => done({ err: e })),
    cmd,
    args,
  );
async function openPart(title) {
  const summary = await $(`summary=${title}`);
  await summary.scrollIntoView({ block: "center" });
  await summary.click();
}
async function click(text) {
  const b = await $(`button=${text}`);
  await b.waitForEnabled();
  await b.click();
}
const field = (label) => $(`[aria-label="${label}"]`);
async function setField(label, value) {
  const f = await field(label);
  await f.waitForDisplayed();
  await f.scrollIntoView({ block: "center" });
  // WebDriver's setValue does not reliably fire React's change event on a
  // filled number box, and a typed key is now and then lost: type like a
  // user and check what the box shows, trying again if needed.
  const want = String(value);
  for (let attempt = 0; attempt < 3; attempt++) {
    await f.click();
    await browser.keys(["Control", "a"]);
    for (const k of want.split("")) await browser.keys(k);
    try {
      await browser.waitUntil(async () => (await f.getValue()) === want, { timeout: 2000 });
      return;
    } catch {
      // try again
    }
  }
  assert.equal(await f.getValue(), want, `${label} shows ${want}`);
}

describe("Homebrew AI Opponents", () => {
  before(async () => {
    await browser.setWindowSize(1500, 1000);
  });

  it("builds a Super Healer opponent", async () => {
    await heading("Welcome to Homebrew");
    await nav("Projects");
    await heading("Projects");
    await click("New project");
    const nameInput = await $('[role="dialog"] input');
    await nameInput.waitForDisplayed();
    await nameInput.setValue("Opponents Game");
    await (await $('[role="dialog"]')).$("button=Create project").click();
    await heading("Opponents Game");

    await nav("AI Opponents");
    await heading("AI Opponents");
    const list = await $('ul[aria-label="Computer opponents"]');
    await list.waitForDisplayed();
    assert.match(await list.getText(), /Fire Devotee/);
    await click("New opponent");
    const dialog = await $('[role="dialog"]');
    await (await dialog.$('input[aria-label="Name"]')).setValue("Super Healer");
    await dialog.$("button=Create and open").click();
    await heading("Super Healer");

    await (await $("label*=Play for its goals")).click();
    await openPart("Staged goals");
    await click("Add staged goal");
    await (await field("Staged goal 1 resource")).selectByVisibleText("Health");
    await setField("Staged goal 1 checkpoint 1 round", 5);
    await setField("Staged goal 1 checkpoint 1 value", 30);
    await click("Add checkpoint");
    await setField("Staged goal 1 checkpoint 2 round", 20);
    await setField("Staged goal 1 checkpoint 2 value", 100);
    await (await field("Staged goal 1 after last")).selectByVisibleText("Switch to playing to win");
    await openPart("Handicaps");
    await setField("Health at the start", 5);
    await openPart("Pacing and talk");
    await click("Add talk rule");
    const line = await field("Talk rule 1 line 1");
    await line.scrollIntoView({ block: "center" });
    // Typed key by key, WebKit's driver can drop the space; setValue types the whole text.
    await line.setValue("Time to heal.");
    await browser.waitUntil(async () => (await line.getValue()) === "Time to heal.", { timeoutMsg: "the line is typed" });

    const summary = await $('aside[aria-label="Summary"]');
    await browser.waitUntil(async () => /Handicap: \+5 Health at the start/.test(await summary.getText()), { timeoutMsg: "summary shows the handicap" });
    await snap("ai-opponents-1-super-healer");
    await click("Save");
    await $("div=Saved.").waitForDisplayed();

    const setup = (await invoke("get_setup", {})).ok;
    const healer = setup.aiOpponents.find((o) => o.name === "Super Healer");
    assert.ok(healer, "saved");
    assert.equal(healer.data.win, "goalsFirst");
    assert.deepEqual(
      healer.data.staged[0].checkpoints.map((c) => [c.round, c.value]),
      [
        [5, 30],
        [20, 100],
      ],
    );
  });

  it("starts a test bench match against it", async () => {
    await nav("Test bench");
    await heading("Test bench");
    await (await $('select[aria-label="Player 1 deck"]')).selectByVisibleText("Fire demo deck (75 cards)");
    await (await $('select[aria-label="Player 2 deck"]')).selectByVisibleText("Earth demo deck (75 cards)");
    await (await $('select[aria-label="Goes first"]')).selectByVisibleText("Player 1");
    await (await $('select[aria-label="Player 2 is played by"]')).selectByVisibleText("Super Healer");
    await click("Start match");
    await browser.waitUntil(async () => !!(await invoke("test_match_view", { viewer: { type: "developer" } })).ok, { timeoutMsg: "match started" });
    const view = (await invoke("test_match_view", { viewer: { type: "developer" } })).ok;
    assert.equal(view.ai?.[0]?.player, 1);
    assert.equal(view.ai[0].name, "Super Healer");
    const health = (p) => view.view.players[p].resources.find((r) => r.name === "Health").value;
    assert.equal(health(1), health(0) + 5, "the handicap applies");
    assert.equal(view.aiTalk?.[0]?.text, "Time to heal.", "it speaks when the match starts");
    const log = await $('section[aria-label="Match log"]');
    await browser.waitUntil(async () => /Super Healer: “Time to heal\.”/.test(await log.getText()), { timeoutMsg: "the line is in the log" });
    await snap("ai-opponents-2-match");
  });

  it("watches a match from its editor, with its staged goals in the thinking panel", async () => {
    await nav("AI Opponents");
    await heading("AI Opponents");
    const row = await $("li*=Super Healer");
    await row.$("button=Edit").click();
    await heading("Super Healer");
    const panel = await $('section[aria-label="Try it out"]');
    await panel.scrollIntoView({ block: "center" });
    await (await panel.$('select[aria-label="Its deck for trying out"]')).selectByVisibleText("Earth demo deck");
    await (await panel.$('select[aria-label="Other side\'s deck"]')).selectByVisibleText("Fire demo deck");
    // The button turns on once both deck choices have reached the screen.
    const watch = await panel.$("button=Watch a match");
    await watch.waitForEnabled();
    // The driver can click while the choices are still changing the panel; then nothing opens.
    const bench = await $("h1=Test bench");
    for (let tries = 0; tries < 3 && !(await bench.isDisplayed()); tries++) {
      if ((await watch.isExisting()) && (await watch.isEnabled())) await watch.click();
      await bench.waitForDisplayed({ timeout: 5000 }).catch(() => undefined);
    }
    await heading("Test bench");
    await browser.waitUntil(
      async () => {
        const v = (await invoke("test_match_view", { viewer: { type: "developer" } })).ok;
        return v && v.ai?.length === 2 && v.ai.some((a) => a.name === "Super Healer" && a.stages?.length === 1);
      },
      { timeoutMsg: "the watched match starts with both computers" },
    );
    const study = await $('details[aria-label="Computer thinking"]');
    await study.waitForDisplayed();
    assert.match(await study.getText(), /Staged goals now/);
    await snap("ai-opponents-3-watch");
  });
});
