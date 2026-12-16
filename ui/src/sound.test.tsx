// Sound effects and music: which match events play which sounds, music
// claims (menu under battle), the player's volume settings, and the Rules
// editor's Sound and music section.
import { act, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Asset, MatchLogLine, MatchView, SetupSnapshot, SoundRules } from "./api/types";
import { demoCards, demoSnapshot } from "./test/demoSnapshot";

const mockApi = vi.hoisted(() => ({ saveRules: vi.fn(), listAssets: vi.fn(), importAssets: vi.fn() }));
vi.mock("./api/client", async (orig) => {
  const actual = await orig<typeof import("./api/client")>();
  return { ...actual, api: mockApi };
});

import { planSounds } from "./audio/useGameSounds";
import { claimMusic, currentMusic, playCue, playEvent, setAudioBackend, type AudioHandle } from "./audio/player";
import { effectiveVolume, setSoundSettings, soundSettings } from "./audio/settings";
import { RulesEditor } from "./setup/RulesEditor";
import { FrontEndShell } from "./frontend/FrontEndShell";
import { presetFrontEnd } from "./frontend/model";

const cards = demoCards();
const map = new Map(cards.map((c) => [c.id, c]));

const sound: SoundRules = {
  events: { play: { assetId: "s-play" }, draw: { assetId: "s-draw" }, damage: { assetId: "s-hit", volume: 50 }, attack: { assetId: "s-atk" }, ability: { assetId: "s-abl" }, destroyed: { assetId: "s-die" }, win: { assetId: "s-win" }, lose: { assetId: "s-lose" }, button: { assetId: "s-btn" } },
  menuMusic: { assetId: "m-menu" },
  battleMusic: { assetId: "m-battle", volume: 70 },
};
const withSound = (s: SetupSnapshot = demoSnapshot()): SetupSnapshot => ({ ...s, rules: { ...s.rules, sound } });

const view = (viewer: MatchView["viewer"] = { type: "player", player: 0 }) =>
  ({
    viewer,
    zones: [
      { zone: "hand", role: "hand" },
      { zone: "field", role: "play" },
      { zone: "discard", role: "discard" },
    ],
  }) as unknown as MatchView;

let seq = 0;
const line = (event: Record<string, unknown>): MatchLogLine => ({ seq: ++seq, turn: 1, text: "", event: event as MatchLogLine["event"] });
const zone = (z: string) => ({ zone: z, owner: 0 });

/** A backend that records what is played. */
function fakeBackend() {
  const made: (AudioHandle & { url: string; playing: boolean })[] = [];
  setAudioBackend({
    create(url) {
      const h = {
        url,
        volume: 1,
        loop: false,
        playing: false,
        play() {
          h.playing = true;
        },
        pause() {
          h.playing = false;
        },
      };
      made.push(h);
      return h;
    },
  });
  return made;
}

beforeEach(() => {
  localStorage.clear();
  vi.useRealTimers();
});
afterEach(() => setAudioBackend(null));

describe("match sounds", () => {
  it("plays each event's sound once per update, in order", () => {
    const scout = cards.find((c) => c.name === "Ember Scout")!;
    const plan = planSounds(
      [
        line({ type: "cardMoved", instance: 1, cardId: scout.id, from: zone("deck"), to: zone("hand"), cause: "draw" }),
        line({ type: "cardMoved", instance: 2, cardId: scout.id, from: zone("deck"), to: zone("hand"), cause: "draw" }),
        line({ type: "cardPlayed", instance: 1, cardId: scout.id, player: 0, to: zone("field") }),
        line({ type: "damaged", source: 1, instance: 5, amount: 2 }),
        line({ type: "cardMoved", instance: 5, cardId: scout.id, from: zone("field"), to: zone("discard"), cause: "stateCheck" }),
      ],
      view(),
      withSound(),
      map,
    );
    expect(plan).toEqual(["draw", "play", "damage", "destroyed"]);
  });

  it("leaves out events the game has no sound for, and the ability sound under an attack", () => {
    const plan = planSounds(
      [line({ type: "shuffled", zone: zone("deck") }), line({ type: "abilityActivated", source: 3, controller: 0, ability: "attack" }), line({ type: "attacked", attacker: 3, controller: 0, targetPlayer: 1 })],
      view(),
      withSound(),
      map,
    );
    expect(plan).toEqual(["attack"]);
  });

  it("does not count a spell going to the discard pile after it is played as destroyed", () => {
    const fireball = cards.find((c) => c.name === "Fireball")!;
    const plan = planSounds([line({ type: "cardMoved", instance: 7, cardId: fireball.id, from: zone("field"), to: zone("discard"), cause: "effect" })], view(), withSound(), map);
    expect(plan).toEqual([]);
  });

  it("plays win for the winner's seat and lose for the other", () => {
    const end = [line({ type: "matchEnded", winners: [1], reason: "" })];
    expect(planSounds(end, view({ type: "player", player: 1 }), withSound(), map)).toEqual(["win"]);
    expect(planSounds(end, view({ type: "player", player: 0 }), withSound(), map)).toEqual(["lose"]);
    expect(planSounds(end, view({ type: "developer" }), withSound(), map)).toEqual(["win"]);
  });

  it("is silent for a game without sounds", () => {
    expect(planSounds([line({ type: "cardPlayed", instance: 1, player: 0, to: zone("field") })], view(), demoSnapshot(), map)).toEqual([]);
  });
});

describe("playing sounds", () => {
  it("plays at the sound's volume times the player's settings, and not at all when sound is off", () => {
    const made = fakeBackend();
    setSoundSettings({ master: 50, effects: 100, enabled: true });
    playCue({ assetId: "a", volume: 50 });
    expect(made).toHaveLength(1);
    expect(made[0].url).toContain("a");
    expect(made[0].volume).toBeCloseTo(0.25);
    expect(made[0].playing).toBe(true);
    setSoundSettings({ enabled: false });
    playEvent(sound, "play");
    expect(made).toHaveLength(1);
  });

  it("remembers the settings and keeps them in range", () => {
    setSoundSettings({ music: 30 });
    expect(soundSettings().music).toBe(30);
    localStorage.setItem("cardforge.sound", JSON.stringify({ master: 400, music: "x" }));
    expect(soundSettings()).toMatchObject({ master: 100, music: 60, enabled: true });
    expect(effectiveVolume({ enabled: true, master: 100, effects: 100, music: 50 }, "music", 50)).toBeCloseTo(0.25);
  });

  it("plays the newest music claim, and goes back to the menu music when the match ends", () => {
    vi.useFakeTimers();
    const made = fakeBackend();
    const menu = claimMusic({ assetId: "m-menu" });
    expect(currentMusic()).toBe("m-menu");
    expect(made[0].loop).toBe(true);
    const battle = claimMusic({ assetId: "m-battle" });
    expect(currentMusic()).toBe("m-battle");
    vi.advanceTimersByTime(1000);
    expect(made[0].playing).toBe(false);
    battle.release();
    expect(currentMusic()).toBe("m-menu");
    // Music at 0% plays nothing.
    setSoundSettings({ music: 0 });
    expect(currentMusic()).toBe(null);
    setSoundSettings({ music: 60 });
    expect(currentMusic()).toBe("m-menu");
    menu.release();
    expect(currentMusic()).toBe(null);
  });
});

describe("front end sounds", () => {
  it("plays menu music and the button sound, and offers volume settings", async () => {
    const made = fakeBackend();
    const s = withSound();
    const front = presetFrontEnd("classic", {}, s.rules, cards.map((c) => c.id));
    const { unmount } = render(
      <FrontEndShell front={front} snap={s} cards={cards} gameName="Demo" gameKey="g" profile={null} saveProfile={async (p) => p} ownership={null} renderBuiltIn={() => null} />,
    );
    expect(currentMusic()).toBe("m-menu");
    const settings = screen.getAllByRole("button").find((b) => /settings/i.test(b.textContent ?? ""));
    expect(settings).toBeTruthy();
    await userEvent.click(settings!);
    expect(made.some((h) => h.url.includes("s-btn"))).toBe(true);
    const panel = screen.getByLabelText("Sound settings");
    fireEvent.change(within(panel).getByLabelText("Music volume"), { target: { value: "20" } });
    expect(soundSettings().music).toBe(20);
    unmount();
    expect(currentMusic()).toBe(null);
  });
});

describe("Rules › Sound and music", () => {
  const audio: Asset[] = [
    { id: "snd1", kind: "sounds", relativePath: "assets/sounds/hit.ogg", originalFilename: "hit.ogg", sha256: "", sizeBytes: 10, mime: "audio/ogg", importedAt: "" },
    { id: "img1", kind: "artwork", relativePath: "assets/artwork/a.png", originalFilename: "a.png", sha256: "", sizeBytes: 10, mime: "image/png", importedAt: "" },
  ];

  it("picks a sound for an event, sets its volume and saves it in the rules", async () => {
    mockApi.saveRules.mockResolvedValue(undefined);
    const snap = demoSnapshot();
    render(<RulesEditor snap={snap} assets={audio} onSaved={async () => undefined} />);
    await userEvent.click(screen.getByRole("button", { name: /Sound and music/ }));
    const pick = screen.getByLabelText("Damage sound");
    // Only sound files are offered.
    expect(within(pick).queryByText("a.png")).toBeNull();
    await userEvent.selectOptions(pick, "snd1");
    fireEvent.change(screen.getByLabelText("Damage volume"), { target: { value: "40" } });
    await userEvent.selectOptions(screen.getByLabelText("Battle music sound"), "snd1");
    await userEvent.click(screen.getByRole("button", { name: "Save rules" }));
    await waitFor(() => expect(mockApi.saveRules).toHaveBeenCalled());
    const saved = mockApi.saveRules.mock.calls[0][0];
    expect(saved.sound).toEqual({ events: { damage: { assetId: "snd1", volume: 40 } }, battleMusic: { assetId: "snd1" } });
  });

  it("removes the sound settings entirely when every sound is cleared", async () => {
    mockApi.saveRules.mockResolvedValue(undefined);
    const snap = { ...demoSnapshot() };
    snap.rules = { ...snap.rules, sound: { events: { play: { assetId: "snd1" } } } };
    render(<RulesEditor snap={snap} assets={audio} onSaved={async () => undefined} />);
    await userEvent.click(screen.getByRole("button", { name: /Sound and music/ }));
    await act(async () => {
      await userEvent.selectOptions(screen.getByLabelText("Card played sound"), "");
    });
    await userEvent.click(screen.getByRole("button", { name: "Save rules" }));
    await waitFor(() => expect(mockApi.saveRules).toHaveBeenCalled());
    expect("sound" in mockApi.saveRules.mock.calls[0][0]).toBe(false);
  });
});
