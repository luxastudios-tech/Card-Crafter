// The rulebook end to end: written from the demo game's rules, changed, saved
// and written to a web page, through the real app and its files.
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";

const dataRoot = process.env.CARDFORGE_DATA_ROOT;
const out = path.join(dataRoot, "rulebook-out");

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

/** Call a Tauri command from the page. */
async function invoke(cmd, args = {}) {
  const r = await browser.executeAsync(
    (cmd, args, done) => {
      window.__TAURI_INTERNALS__.invoke(cmd, args).then(
        (ok) => done({ ok }),
        (err) => done({ err }),
      );
    },
    cmd,
    args,
  );
  if (r.err) throw new Error(`${cmd}: ${JSON.stringify(r.err)}`);
  return r.ok;
}

/** Native folder pickers cannot be driven: answer the app's request for one with `folder`. */
const answerFolder = (folder) =>
  browser.execute((folder) => {
    const real = window.fetch;
    window.fetch = (url, options) =>
      decodeURIComponent(String(url)).endsWith("plugin:dialog|open")
        ? Promise.resolve(new Response(JSON.stringify(folder), { headers: { "Content-Type": "application/json", "Tauri-Response": "ok" } }))
        : real(url, options);
  }, folder);

describe("Homebrew rulebook", () => {
  before(async () => {
    await browser.setWindowSize(1500, 1000);
    fs.mkdirSync(out, { recursive: true });
  });

  /** Text of the preview page. */
  const preview = () => browser.execute(() => document.querySelector('iframe[title="Rulebook preview"]')?.contentDocument?.body?.innerText ?? "");
  const setText = (el, text) =>
    browser.execute(
      (el, text) => {
        const proto = el.tagName === "TEXTAREA" ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
        Object.getOwnPropertyDescriptor(proto, "value").set.call(el, text);
        el.dispatchEvent(new Event("input", { bubbles: true }));
      },
      el,
      text,
    );

  it("writes the rules of the game by itself", async () => {
    await heading("Welcome to Homebrew");
    await nav("Projects");
    await heading("Projects");
    await (await $("button=New project")).click();
    const dialog = await $('[role="dialog"]');
    await dialog.$("input").setValue("Book Game");
    await dialog.$("button=Create project").click();
    await heading("Book Game");
    await nav("Rulebook");
    await heading("Rulebook");
    await browser.waitUntil(async () => /A player with 0 Health loses/.test(await preview()), { timeoutMsg: "the written rules" });
    await snap("rulebook-start");
  });

  it("keeps the creator's text and notices when the rules change", async () => {
    await (await $("button=How to win")).click();
    await setText(await $('textarea[aria-label="Text of How to win"]'), "Bring your rival to **0 Health**.");
    const card = (await invoke("query_cards", { query: { search: "Ember Scout" } })).cards.find((c) => c.name === "Ember Scout");
    await browser.execute((id) => {
      const s = [...document.querySelectorAll("select")].find((x) => [...x.options].some((o) => o.value === id));
      Object.getOwnPropertyDescriptor(HTMLSelectElement.prototype, "value").set.call(s, id);
      s.dispatchEvent(new Event("change", { bubbles: true }));
    }, card.id);
    await browser.waitUntil(async () => /Bring your rival to 0 Health/.test(await preview()), { timeoutMsg: "the new text" });
    await browser.waitUntil(() => browser.execute(() => !!document.querySelector('iframe[title="Rulebook preview"]').contentDocument.querySelector(".sample img")), { timeoutMsg: "the sample card" });
    await (await $("button=Save")).click();
    await (await $("div*=Rulebook saved")).waitForDisplayed();
    await snap("rulebook-edited");

    const { rules } = await invoke("get_setup");
    assert.equal(rules.rulebook.sections.filter((s) => s.text !== undefined).length, 1);
    rules.winConditions = rules.winConditions.slice(0, 1);
    await invoke("save_rules", { rules });
    await nav("Cards");
    await heading("Cards");
    await nav("Rulebook");
    await heading("Rulebook");
    await (await $("span=Rules changed")).waitForDisplayed();
    await browser.waitUntil(async () => /Bring your rival to 0 Health/.test(await preview()), { timeoutMsg: "the kept text" });
    await (await $("button=How to win")).click();
    await (await $("button=My text is right")).click();
    await (await $("span=Rules changed")).waitForExist({ reverse: true });
  });

  it("saves a web page with everything inside", async () => {
    await answerFolder(out);
    await (await $("button=Save web page…")).click();
    await (await $("div*=rulebook.html")).waitForDisplayed({ timeout: 30000 });
    const html = fs.readFileSync(path.join(out, "Book Game rulebook.html"), "utf8");
    assert.match(html, /Bring your rival to <strong>0 Health<\/strong>/);
    assert.match(html, /<div class="sample-card"[^>]*><img src="data:image\/png/);
    assert.doesNotMatch(html, /src="(?!data:)/);
    if (process.env.E2E_SCREENSHOTS) fs.copyFileSync(path.join(out, "Book Game rulebook.html"), path.join(process.env.E2E_SCREENSHOTS, "rulebook.html"));
  });
});
