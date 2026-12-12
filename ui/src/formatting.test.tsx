// Formatting markup in card text, how it is laid out and drawn, and the
// collapsible formatting toolbar in the card editor.
import { fireEvent, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useRef, useState } from "react";
import { describe, expect, it } from "vitest";
import { BraceInput } from "./components/BraceInput";
import { clearSelection, FormatToolbar, formatShortcut, wrapSelection } from "./components/FormatToolbar";
import { CardSvg } from "./render/CardSvg";
import { fontAssets } from "./render/fonts";
import { markupFonts, parseMarkup, plainText } from "./render/markup";
import { keywordSegments } from "./render/resolve";
import { estimate, layoutText } from "./render/textLayout";
import { baseComponent, emptyTemplate } from "./templates/model";
import { demoSnapshot } from "./test/demoSnapshot";
import type { Asset, TemplateData } from "./api/types";

const snap = demoSnapshot();
const frame = () => new Promise((r) => requestAnimationFrame(() => r(null)));

describe("formatting markup", () => {
  it("reads bold, italic, underline, strikethrough, fonts and colors", () => {
    expect(parseMarkup("Deal **3** damage.")).toEqual([{ text: "Deal " }, { text: "3", bold: true }, { text: " damage." }]);
    expect(parseMarkup("*a* __b__ ~~c~~")).toEqual([
      { text: "a", italic: true },
      { text: " " },
      { text: "b", underline: true },
      { text: " " },
      { text: "c", strike: true },
    ]);
    expect(parseMarkup("***both***")).toEqual([{ text: "both", bold: true, italic: true }]);
    expect(parseMarkup("[font=serif]Old [color=#ff0000]red[/color][/font] end")).toEqual([
      { text: "Old ", font: "serif" },
      { text: "red", font: "serif", color: "#ff0000" },
      { text: " end" },
    ]);
  });

  it("keeps unpaired markers, bad tags and escaped characters as typed", () => {
    expect(plainText("2 * 3 = 6")).toBe("2 * 3 = 6");
    expect(plainText("snake__case")).toBe("snake__case");
    expect(plainText("[color=red]x[/color]")).toBe("[color=red]x[/color]");
    expect(plainText("\\*not italic\\*")).toBe("*not italic*");
    expect(plainText("[/font] stray")).toBe("[/font] stray");
  });

  it("finds imported fonts named in the text", () => {
    expect(markupFonts("[font=serif]a[/font] [font=abc-123]b[/font]")).toEqual(["abc-123"]);
    const t: TemplateData = { ...emptyTemplate(750, 1050), components: [baseComponent({ id: "rules", kind: "text", field: "text" })] };
    expect(fontAssets(t, { name: "X", cardTypeId: "u", values: { text: "[font=f-1]Hi[/font]" } })).toEqual(["f-1"]);
  });

  it("keeps keyword bolding inside formatted runs", () => {
    expect(keywordSegments("*Has {ranged}*", snap)).toEqual([
      { text: "Has ", italic: true },
      { text: "Ranged", italic: true, bold: true },
    ]);
  });

  it("wraps styled runs and measures them in their own font", () => {
    const font = { family: "Arial", weight: 400, italic: false };
    const seen: string[] = [];
    const lay = layoutText(
      parseMarkup("one [font=serif]two three[/font] four"),
      { size: 20, minSize: 20, autoShrink: false, lineHeight: 1.2, width: 1000, height: 100, font },
      (t, s, f, b) => {
        seen.push(`${t}|${f.family.includes("Georgia") ? "serif" : "base"}`);
        return estimate(t, s, b);
      },
    );
    expect(seen).toContain("two|serif");
    expect(seen).toContain("four|base");
    expect(lay.lines).toHaveLength(1);
    expect(lay.lines[0].segments).toEqual([{ text: "one " }, { text: "two three", font: "serif" }, { text: " four" }]);
  });

  it("draws each style as its own tspan", () => {
    const t: TemplateData = { ...emptyTemplate(750, 1050), components: [baseComponent({ id: "rules", kind: "text", text: "**B** *I* __U__ ~~S~~ [color=#00ff00]G[/color] [font=mono]M[/font]", w: 700, h: 300 })] };
    const unit = snap.cardTypes[0];
    const { container } = render(<CardSvg template={t} card={{ name: "X", cardTypeId: unit.id, values: {} }} ctx={{ snap, assetHref: (id) => id }} />);
    const spans = [...container.querySelectorAll('[data-component="rules"] tspan tspan')];
    const by = (txt: string) => spans.find((s) => s.textContent?.trim() === txt)!;
    expect(by("B").getAttribute("font-weight")).toBe("700");
    expect(by("I").getAttribute("font-style")).toBe("italic");
    expect(by("U").getAttribute("text-decoration")).toBe("underline");
    expect(by("S").getAttribute("text-decoration")).toBe("line-through");
    expect(by("G").getAttribute("fill")).toBe("#00ff00");
    expect(by("M").getAttribute("font-family")).toMatch(/Consolas/);
    expect(container.textContent).not.toContain("**");
  });
});

describe("formatting toolbar", () => {
  it("wraps and unwraps the selection", () => {
    expect(wrapSelection("Deal 3 damage", 5, 6, "**", "**")).toEqual({ text: "Deal **3** damage", start: 7, end: 8 });
    expect(wrapSelection("Deal **3** damage", 7, 8, "**", "**")).toEqual({ text: "Deal 3 damage", start: 5, end: 6 });
    expect(wrapSelection("Deal **3** damage", 5, 10, "**", "**")).toEqual({ text: "Deal 3 damage", start: 5, end: 6 });
    // Italic next to bold adds stars rather than eating the bold marker.
    expect(wrapSelection("**x**", 2, 3, "*", "*").text).toBe("***x***");
    expect(wrapSelection("ab", 1, 1, "__", "__")).toEqual({ text: "a____b", start: 3, end: 3 });
    expect(clearSelection("**a** *b*", 0, 5)).toEqual({ text: "a *b*", start: 0, end: 1 });
    expect(clearSelection("**a** *b*", 3, 3).text).toBe("a b");
  });

  function Harness({ assets = [] as Asset[] }) {
    const [v, setV] = useState("Deal 3 damage");
    const ref = useRef<HTMLInputElement | HTMLTextAreaElement | null>(null);
    return (
      <>
        <FormatToolbar target={ref} value={v} onChange={setV} assets={assets} label="Rules text" />
        <BraceInput multiline inputRef={ref} aria-label="Rules text" value={v} onValueChange={setV} suggestions={[]} onKeyDown={(e) => formatShortcut(e, v, setV)} />
        <output aria-label="Value">{v}</output>
      </>
    );
  }

  it("opens and closes with the caret, and remembers it", async () => {
    localStorage.clear();
    const user = userEvent.setup();
    const { unmount } = render(<Harness />);
    expect(screen.queryByRole("toolbar")).toBeNull();
    await user.click(screen.getByRole("button", { name: "Show formatting for Rules text" }));
    expect(screen.getByRole("toolbar", { name: "Rules text formatting" })).toBeInTheDocument();
    unmount();
    render(<Harness />);
    expect(screen.getByRole("toolbar")).toBeInTheDocument();
    await user.click(screen.getByRole("button", { name: "Hide formatting for Rules text" }));
    expect(screen.queryByRole("toolbar")).toBeNull();
  });

  it("formats the selected text from the buttons, the font list and Ctrl+B", async () => {
    localStorage.setItem("cardforge.formatToolbar", "open");
    const user = userEvent.setup();
    const font = { id: "font-1", kind: "fonts", originalFilename: "Fancy.ttf", mime: "font/ttf" } as Asset;
    render(<Harness assets={[font]} />);
    const box = screen.getByRole("combobox", { name: "Rules text" }) as HTMLTextAreaElement;
    box.setSelectionRange(5, 6);
    await user.click(screen.getByRole("button", { name: "Bold" }));
    expect(screen.getByLabelText("Value").textContent).toBe("Deal **3** damage");
    // The toolbar puts the selection back on the next frame; select after that.
    await frame();
    box.setSelectionRange(0, 4);
    await user.selectOptions(screen.getByRole("combobox", { name: "Font for selected text" }), "font-1");
    expect(screen.getByLabelText("Value").textContent).toBe("[font=font-1]Deal[/font] **3** damage");
    await frame();
    // With nothing selected, everything is cleared.
    box.setSelectionRange(0, 0);
    await user.click(screen.getByRole("button", { name: "Clear formatting" }));
    expect(screen.getByLabelText("Value").textContent).toBe("Deal 3 damage");
    await frame();
    box.setSelectionRange(0, 4);
    fireEvent.keyDown(box, { key: "i", ctrlKey: true });
    expect(screen.getByLabelText("Value").textContent).toBe("*Deal* 3 damage");
  });
});
