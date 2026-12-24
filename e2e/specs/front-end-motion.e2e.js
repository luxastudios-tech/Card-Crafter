// Movement in the front end: scenery added in the designer, particles, a
// screen change, and all of it standing still when animations are off.
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";

async function snap(name) {
  const dir = process.env.E2E_SCREENSHOTS;
  if (!dir) return;
  await browser.pause(700);
  fs.mkdirSync(dir, { recursive: true });
  await browser.saveScreenshot(path.join(dir, `${name}.png`));
}
const press = async (el) => {
  await el.waitForExist();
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
/** Running CSS animations inside the first element that matches. */
const running = (selector) => browser.execute((s) => document.querySelector(s)?.getAnimations({ subtree: true }).filter((a) => a.playState === "running").length ?? 0, selector);

describe("Homebrew front end movement", () => {
  before(async () => {
    await browser.setWindowSize(1500, 1000);
    await browser.execute(() => localStorage.removeItem("table-animations"));
  });

  it("adds scenery and movement in the designer", async () => {
    await heading("Welcome to Homebrew");
    await nav("Projects");
    await heading("Projects");
    await press(await $("button=New project"));
    const nameInput = await $('[role="dialog"] input');
    await nameInput.waitForDisplayed();
    await nameInput.setValue("Moving Game");
    await press(await (await $('[role="dialog"]')).$("button=Create project"));
    await heading("Moving Game");
    await nav("Front End");
    await heading("Front End");
    await press(await $('button[aria-label="Use the template Classic"]'));
    await press(await $('button[aria-label="Add animated scenery"]'));
    await (await $('.front-canvas .front-stage .fm-scene-grass')).waitForExist();
    await browser.waitUntil(async () => (await running(".front-canvas .front-stage .fm-scene-grass")) > 50, { timeoutMsg: "the grass sways" });
    // The designer remembers which parts were open.
    if (!(await $('[aria-label="Movement"]').isExisting())) await press(await $("summary=Movement"));
    await (await $('[aria-label="Movement"] select[aria-label="Appears"]')).selectByAttribute("value", "fromBottom");
    await press(await $('button[role="tab"]=Theme'));
    await (await $('select[aria-label="Screens change"]')).selectByAttribute("value", "slide");
    await (await $('select[aria-label="In the air"]')).selectByAttribute("value", "leaves");
    await press(await $("button=Save front end"));
    await browser.waitUntil(async () => (await invoke("get_setup", {})).ok.rules.frontEnd?.transition?.kind === "slide", { timeoutMsg: "saved" });
    await press(await $('button[role="tab"]=Screens'));
    await snap("1-designer");
  });

  it("draws every kind of scenery and particle", async () => {
    const rules = (await invoke("get_setup", {})).ok.rules;
    const box = (i) => ({ x: (i % 3) * 33 + 1, y: i < 3 ? 2 : 52, w: 31, h: 44 });
    const scenes = ["grass", "trees", "clouds", "water", "fire", "fog"];
    const kinds = ["snow", "rain", "embers", "leaves", "petals", "fireflies", "bubbles", "stars"];
    rules.frontEnd.screens.push({ id: "all", name: "All scenery", backgroundColor: "#223355", blocks: scenes.map((scene, i) => ({ id: scene, kind: "scenery", scene, box: box(i) })) });
    for (const kind of kinds) rules.frontEnd.screens.push({ id: kind, name: kind, backgroundColor: "#1b2a3a", backdrop: { seconds: 40, particles: { kind, count: 60 } } });
    const saved = await invoke("save_rules", { rules });
    assert.ok(saved.ok, JSON.stringify(saved.err));
    await nav("Cards");
    await nav("Front End");
    for (const name of ["All scenery", ...kinds]) {
      await press(await (await $('aside[aria-label="Screens"]')).$(`button=${name}`));
      await (await $(`.front-canvas .front-stage[aria-label="${name}"]`)).waitForExist();
      assert.ok((await running(".front-canvas .front-stage")) >= 40, `${name} moves`);
      await snap(`2-${name.replace(" ", "-")}`);
    }
  });

  it("changes screens with a slide in the preview, and stands still with animations off", async () => {
    await press(await $('button[role="tab"]=Preview as player'));
    const play = await $(".front-shell").$("button=Play");
    await play.waitForExist();
    await browser.execute((b) => b.click(), play);
    assert.ok(await browser.execute(() => !!document.querySelector(".fm-page.leaving.slide")), "the old screen slides out");
    await browser.waitUntil(() => browser.execute(() => document.querySelectorAll(".fm-page").length === 1), { timeoutMsg: "one screen left" });
    await snap("3-after-slide");
    await browser.execute(() => localStorage.setItem("table-animations", "off"));
    await nav("Cards");
    await nav("Front End");
    await (await $(".front-canvas .front-stage")).waitForExist();
    assert.equal(await running(".front-canvas .front-stage"), 0);
    await browser.execute(() => localStorage.removeItem("table-animations"));
  });
});
