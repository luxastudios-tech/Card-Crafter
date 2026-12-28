// The loading screen: it follows the front end's theme, and creators change it.
import { useState } from "react";
import { fireEvent, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it } from "vitest";
import type { Asset, FrontEnd, SetupSnapshot } from "./api/types";
import { LoadingDesigner, tidyLoading } from "./frontend/LoadingDesigner";
import { LoadingScreen, lookOf } from "./frontend/LoadingScreen";

const snap = { rules: {}, elements: [] } as unknown as SetupSnapshot;
const show = (front: FrontEnd, cover: string | null = null) => render(<LoadingScreen look={lookOf(snap, [], cover, front)} gameName="Five Realms" connecting />).container;

describe("the loading screen", () => {
  it("shows the name, the cover and the usual text when nothing is set", () => {
    const page = show({}, "cover.png");
    expect(screen.getByRole("heading", { name: "Five Realms" })).toBeInTheDocument();
    expect(screen.getByRole("status")).toHaveTextContent("Connecting to server…");
    expect(page.querySelector(".loading-cover")).toHaveAttribute("src", "cover.png");
    expect(page.querySelector(".loading-sign.bar")).toBeInTheDocument();
  });

  it("takes the theme's picture and logo, unless it has its own", () => {
    const theme = { backgroundAssetId: "themeback", logoAssetId: "themelogo" };
    const usual = show({ theme });
    expect((usual.querySelector(".loading-back") as HTMLElement).style.backgroundImage).toContain("themeback");
    expect(screen.getByRole("img", { name: "Five Realms" }).getAttribute("src")).toContain("themelogo");
    const own = show({ theme, loading: { text: "Opening the gates", backgroundAssetId: "ownback", logoAssetId: "ownlogo", accentColor: "#ff0000", sign: "ring", place: "bottom", tips: ["Rest often."] } });
    expect((own.querySelector(".loading-back") as HTMLElement).style.backgroundImage).toContain("ownback");
    expect(own.querySelector(".loading-logo")?.getAttribute("src")).toContain("ownlogo");
    expect(own.querySelector(".at-bottom")).toBeInTheDocument();
    expect(own.querySelector(".loading-sign.ring")).toBeInTheDocument();
    expect((own.querySelector(".loading-stage") as HTMLElement).style.getPropertyValue("--loading-accent")).toBe("#ff0000");
    expect(screen.getByText("Opening the gates")).toBeInTheDocument();
    expect(screen.getByText("Rest often.")).toBeInTheDocument();
  });

  it("uses a plain color when the creator picks one over the theme's picture", () => {
    expect(show({ theme: { backgroundAssetId: "themeback" }, loading: { backgroundColor: "#112233" } }).querySelector(".loading-back")).toBeNull();
  });

  it("stands in the home scene of ready-drawn screens, in their style", () => {
    const back = (style?: string) => (show({ hub: { enabled: true, style } as never }).querySelector(".loading-back") as HTMLElement).style.backgroundImage;
    expect(back()).toContain("home");
    expect(back("ember")).toContain("ember");
  });

  it("is designed with a preview, and goes back to the theme", async () => {
    const user = userEvent.setup();
    let now: FrontEnd = {};
    const Page = () => {
      const [front, setFront] = useState<FrontEnd>({});
      now = front;
      return <LoadingDesigner front={front} snap={snap} cards={[]} gameName="Five Realms" images={[] as Asset[]} onChange={setFront} />;
    };
    render(<Page />);
    fireEvent.change(screen.getByLabelText("Loading text"), { target: { value: "Waking the dragon" } });
    expect(screen.getByRole("status")).toHaveTextContent("Waking the dragon");
    await user.selectOptions(screen.getByLabelText("What moves"), "dots");
    fireEvent.change(screen.getByLabelText("Tips"), { target: { value: " One \n\nTwo" } });
    fireEvent.blur(screen.getByLabelText("Tips"));
    expect(now.loading).toEqual({ text: "Waking the dragon", sign: "dots", tips: ["One", "Two"] });
    await user.click(screen.getByRole("button", { name: "Follow the theme again" }));
    expect(now.loading).toBeUndefined();
    expect(tidyLoading({ text: "", tips: [], backgroundFit: "tile" })).toBeUndefined();
  });
});
