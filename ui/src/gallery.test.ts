import { describe, expect, it } from "vitest";
import type { Card } from "./api/types";
import { cardFacts, galleryItems } from "./gallery/build";
import { galleryHtml, type GalleryCard } from "./gallery/page";
import { demoCards, demoSnapshot } from "./test/demoSnapshot";

const snap = demoSnapshot();
const ember = demoCards().find((c) => c.name === "Ember Scout")!;

describe("card gallery", () => {
  it("gives every card a file of its own, and double-sided cards two", () => {
    const two: Card = { ...ember, id: "two", name: "Émber Scout!", values: { ...ember.values, $back: { name: "Night", values: {} } } };
    const { items } = galleryItems([ember, two], snap, true);
    expect(items.map((i) => i.pictures.map((p) => p.file))).toEqual([["cards/ember-scout.jpg"], ["cards/ember-scout-2.jpg", "cards/night-back.jpg"]]);
    expect(items[1].entry.back).toEqual({ name: "Night", image: "cards/night-back.jpg" });
    expect(items[0].entry.type).toBeTruthy();
    expect(items[0].entry.facts).toEqual(cardFacts(ember, snap));
    expect(galleryItems([ember], snap, false).items[0].entry.facts).toBeUndefined();
    expect(galleryItems([ember, ember], snap, false).items[1].entry.image).toBe("cards/ember-scout-2.jpg");
  });

  const cards: GalleryCard[] = [
    { name: "Ember </script><b>Scout", image: "cards/a.jpg", type: "Unit", elements: ["Fire"], facts: [["Text", "Draw a card"]], ratio: 0.7, corner: 0.05 },
    { name: "Élan", image: "cards/b.jpg", type: "Spell", elements: ["Water"], ratio: 0.7, corner: 0.05 },
  ];
  const run = (hash = "") => {
    const html = galleryHtml({ title: "My <Game>", intro: "Hello\n\nThere", cards });
    const doc = new DOMParser().parseFromString(html, "text/html");
    document.body.innerHTML = doc.body.innerHTML;
    window.location.hash = hash;
    // The test browser has no dialogs of its own.
    const d = document.querySelector("dialog")!;
    d.showModal = () => d.setAttribute("open", "");
    d.close = () => {
      d.removeAttribute("open");
      d.dispatchEvent(new Event("close"));
    };
    new Function(doc.querySelector("script:not([id])")!.textContent!)();
    return doc;
  };
  const shown = () => [...document.querySelectorAll("main img")].map((i) => (i as HTMLImageElement).alt);
  const pick = (el: Element, value: string, type: string) => {
    (el as HTMLInputElement).value = value;
    el.dispatchEvent(new Event(type));
  };

  it("escapes what it is given and loads nothing from elsewhere", () => {
    const html = galleryHtml({ title: "My <Game>", intro: "", cards });
    expect(html).toContain("<title>My &#60;Game&#62;</title>");
    expect(html).not.toContain("</script><b>");
    expect(html).not.toMatch(/https?:\/\//);
  });

  it("searches without accents or case, and filters", () => {
    run();
    expect(shown()).toEqual([cards[0].name, "Élan"]);
    const q = document.querySelector("#q")!;
    pick(q, "elan", "input");
    expect(shown()).toEqual(["Élan"]);
    expect(document.querySelector("#count")!.textContent).toBe("1 of 2 cards");
    pick(q, "draw", "input");
    expect(shown()).toEqual([cards[0].name]);
    pick(q, "", "input");
    pick(document.querySelector('[aria-label="Element"]')!, "Water", "change");
    expect(shown()).toEqual(["Élan"]);
    expect(document.querySelector('[aria-label="Rarity"]')).toBeNull();
  });

  it("opens a card from its address, with its text", () => {
    run("#elan");
    expect(document.querySelector("dialog")!.hasAttribute("open")).toBe(true);
    expect(document.querySelector("#one-name")!.textContent).toBe("Élan");
    expect((document.querySelector("#next") as HTMLButtonElement).disabled).toBe(true);
    (document.querySelector("#close") as HTMLButtonElement).click();
    expect(window.location.hash).toBe("");
  });
});
