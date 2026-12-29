// Agrees to the terms a new person meets, the way they have to: read to the
// end, tick every box, agree. `who` is a session of either app.
const asked = (who) => who.execute(() => document.querySelector(".terms-page h1")?.textContent ?? null);

/** Agrees to the terms on the page, if there are any. Returns what the page was called. */
export async function agree(who, look) {
  const title = await asked(who);
  if (title === null) return null;
  await who.waitUntil(() => who.execute(() => !!document.querySelector(".terms-check input")), { timeout: 30000, timeoutMsg: "the terms have boxes" });
  if (look) await look(title);
  await who.execute(() => {
    const text = document.querySelector(".terms-text");
    text.scrollTop = text.scrollHeight;
    text.dispatchEvent(new Event("scroll"));
  });
  const boxes = await who.$$(".terms-check input");
  for (const box of boxes) {
    await box.waitForEnabled();
    await box.click();
  }
  const button = await who.$("button=I agree");
  await button.waitForEnabled();
  await button.click();
  await who.waitUntil(async () => (await asked(who)) !== title, { timeout: 60000, timeoutMsg: `"${title}" was agreed to` });
  return title;
}
