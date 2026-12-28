// Publishing: make a publisher key, pick premade decks, publish the demo
// game as a signed .cfgame, and open the file again with every check.
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";

async function snap(name) {
  const dir = process.env.E2E_SCREENSHOTS;
  if (!dir) return;
  await browser.pause(500); // let WebKit paint before the screenshot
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
const setValue = (el, value) =>
  browser.execute(
    (el, value) => {
      Object.getOwnPropertyDescriptor(window.HTMLInputElement.prototype, "value").set.call(el, value);
      el.dispatchEvent(new Event("input", { bubbles: true }));
    },
    el,
    value,
  );

describe("Homebrew publishing", () => {
  before(async () => {
    await browser.setWindowSize(1400, 1000);
  });

  it("publishes the demo game as a signed file", async () => {
    await heading("Welcome to Homebrew");
    await nav("Projects");
    await heading("Projects");
    await press(await $("button=New project"));
    const nameInput = await $('[role="dialog"] input');
    await nameInput.waitForDisplayed();
    await nameInput.setValue("Five Realms");
    await press(await (await $('[role="dialog"]')).$("button=Create project"));
    await heading("Five Realms");

    const decks = (await invoke("list_decks", {})).ok;
    assert.ok(decks.length >= 2, "the demo has decks");

    await nav("Publish");
    await heading("Publish game");
    const check = await $('[aria-label="Publish check"]');
    await check.waitForDisplayed();
    // No key yet: publishing waits for one.
    assert.equal(await (await $("button=Publish to the project's exports folder")).isEnabled(), false);

    await setValue(await $('[aria-label="Publisher key"] input'), "Test Studio");
    await press(await $("button=Make my publisher key"));
    await (await $("button=Back up key…")).waitForDisplayed();
    assert.match(await (await $('[aria-label="Publisher key"]')).getText(), /Back up your publisher key/);

    for (const d of decks.slice(0, 2)) {
      const box = await $(`label=${d.name}`).$("input");
      if (!(await box.isSelected())) await press(box);
    }
    // The game needs terms for its players.
    await browser.waitUntil(async () => /no terms for its players/.test(await check.getText()), { timeoutMsg: "publishing asks for terms" });
    assert.equal(await (await $("button=Publish to the project's exports folder")).isEnabled(), false);
    await nav("Player terms");
    await heading("Player terms");
    const inputs = await $('[aria-label="Sample terms"]').$$("input");
    await setValue(inputs[1], "help@example.com");
    await setValue(inputs[2], "Kansas, United States");
    await press(await $("button=Write the sample"));
    await browser.waitUntil(async () => /made and offered by Test Studio/.test(await $('[aria-label="Preview"]').getText()), { timeoutMsg: "the sample is filled in" });
    await snap("player-terms");
    await press(await $("button=Save"));
    await browser.waitUntil(async () => (await invoke("player_terms", {})).ok.problem === null, { timeoutMsg: "the terms are saved" });
    await nav("Publish");
    await heading("Publish game");
    await check.waitForDisplayed();
    for (const d of decks.slice(0, 2)) {
      const box = await $(`label=${d.name}`).$("input");
      if (!(await box.isSelected())) await press(box);
    }
    await browser.waitUntil(async () => /2 premade decks/.test(await check.getText()), { timeoutMsg: "check counts the decks" });
    const publish = await $("button=Publish to the project's exports folder");
    await browser.waitUntil(() => publish.isEnabled(), { timeoutMsg: "publish allowed" });
    await snap("publish-ready");

    await press(publish);
    await browser.waitUntil(async () => /Published Five Realms version 1\.0\.0/.test(await $("main").getText()), {
      timeout: 30000,
      timeoutMsg: "published",
    });
    await (await $("input[value='1.0.1']")).waitForExist();
    await browser.execute(() => {
      document.querySelector("main").scrollTo(0, 0);
      window.scrollTo(0, 0);
    });
    await snap("publish-done");

    const project = (await invoke("current_project", {})).ok;
    const file = path.join(project.summary.path, "exports", "five-realms-1.0.0.cfgame");
    const info = await invoke("inspect_game_file", { path: file });
    assert.ok(info.ok, JSON.stringify(info.err));
    assert.equal(info.ok.manifest.name, "Five Realms");
    assert.equal(info.ok.manifest.publisher.name, "Test Studio");
    assert.equal(info.ok.decks.length, 2);
    assert.ok(info.ok.packageHash.startsWith("sha256:"));

    // One changed byte and the file is refused.
    const bytes = fs.readFileSync(file);
    bytes[Math.floor(bytes.length / 2)] ^= 1;
    const bad = file.replace(".cfgame", "-changed.cfgame");
    fs.writeFileSync(bad, bytes);
    const refused = await invoke("inspect_game_file", { path: bad });
    assert.ok(refused.err, "a changed file is refused");
  });

  it("packs the published game as a standalone zip", async () => {
    // The Player is found next to Homebrew in a development build.
    const sa = (await invoke("standalone_info", {})).ok;
    if (!sa.available) {
      console.log("Homebrew Player is not built next to Homebrew; skipping the standalone pack");
      return;
    }
    const section = await $('[aria-label="Standalone game"]');
    await section.scrollIntoView();
    await (await section.$("button=Pack the version just published…")).waitForDisplayed();
    await snap("publish-standalone");
    const project = (await invoke("current_project", {})).ok;
    const file = path.join(project.summary.path, "exports", "five-realms-1.0.0.cfgame");
    const name = (await invoke("standalone_zip_name", { gameFile: file })).ok;
    assert.match(name, /^FiveRealms-1\.0\.0-(windows|linux|macos)\.zip$/);
    const dest = path.join(project.summary.path, "exports", name);
    const r = await invoke("export_standalone", { gameFile: file, destFile: dest });
    assert.ok(r.ok, JSON.stringify(r.err));
    assert.ok(fs.statSync(dest).size > 1000000, "the zip holds the Player program");
    assert.equal(r.ok.version, "1.0.0");
  });

  it("lists what changed since the last version, with notes for players", async () => {
    const card = (await invoke("list_cards", { query: {} })).ok.find((c) => Number.isInteger(c.values.attack));
    const saved = await invoke("save_card", { card: { id: card.id, cardTypeId: card.cardTypeId, name: card.name, templateId: card.templateId, layout: card.layout, values: { ...card.values, attack: 9 } } });
    assert.ok(saved.ok, JSON.stringify(saved.err));
    await nav("Projects");
    await heading("Projects");
    await nav("Publish");
    await heading("Publish game");
    const more = await $("summary*=Since you last published");
    await more.waitForDisplayed();
    assert.match(await more.getText(), /0 new, 1 changed, 0 removed/);
    await press(more);
    assert.match(await (await $('section[aria-label="Changed cards"]')).getText(), new RegExp(`${card.name}[^]*Attack: ${card.values.attack} [^]*9`));
    await (await $('textarea[placeholder="What did you add or change?"]')).setValue("A stronger card.");
    await more.scrollIntoView();
    await snap("publish-whats-new");
    const publish = await $("button=Publish to the project's exports folder");
    await browser.waitUntil(() => publish.isEnabled(), { timeoutMsg: "publish allowed" });
    await press(publish);
    await browser.waitUntil(async () => /Published Five Realms version 1\.0\.1/.test(await $("main").getText()), { timeout: 30000, timeoutMsg: "published" });
    const project = (await invoke("current_project", {})).ok;
    const info = await invoke("inspect_game_file", { path: path.join(project.summary.path, "exports", "five-realms-1.0.1.cfgame") });
    assert.deepEqual(info.ok.manifest.whatsNew.notes.map((n) => [n.version, n.text]), [["1.0.1", "A stronger card."]]);
  });
});
