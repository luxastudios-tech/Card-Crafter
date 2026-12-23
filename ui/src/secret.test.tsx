import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { useState } from "react";
import { describe, expect, it, vi } from "vitest";
import type { Ability, MatchView, Phase, Step } from "./api/types";
import { describeAbility } from "./effects/describe";
import { SecretPickStep } from "./effects/secretPick";
import { decisionKeys, resultKeys } from "./effects/stepKinds";
import { SecretPhaseFields } from "./setup/SecretPhaseFields";
import { SecretPanel } from "./table/secret";
import { demoSnapshot } from "./test/demoSnapshot";

const snap = demoSnapshot();
type SecretPick = Extract<Step, { do: "secretPick" }>;

const words = (steps: Step[]) => describeAbility({ id: "a", trigger: { event: "played" }, steps } as Ability, { snap, library: [], cards: [] } as never);

describe("everyone picks in secret", () => {
  const step: SecretPick = {
    do: "secretPick",
    key: "plan",
    pick: {
      kind: "option",
      options: [
        { label: "Rest", steps: [{ do: "effect", effect: "cardforge.draw", params: { count: 1 }, target: "each" }] },
        { label: "Fight", steps: [] },
      ],
    },
  };

  it("says what happens in words", () => {
    expect(words([step])).toContain('each player secretly picks one, all are shown together, and each pick happens: "Rest":');
    expect(words([step])).toContain("that player");
    expect(words([{ do: "secretPick", key: "n", who: "opponent", pick: { kind: "number", min: 1, max: 5 }, then: step.pick.kind === "option" ? step.pick.options[0].steps.map((s) => ({ ...s, target: "n" })) : [] }])).toMatch(/each opponent secretly picks a number from 1 to 5.*whoever picked the highest/);
    expect(words([{ do: "secretPick", key: "c", pick: { kind: "card", optional: true } }])).toContain("up to one of their own cards");
    expect([decisionKeys([step]), resultKeys([step])]).toEqual([["plan"], ["plan"]]);
  });

  it("switches between options, numbers and cards", async () => {
    const user = userEvent.setup();
    let now: SecretPick = step;
    function Harness() {
      const [s, set] = useState(step);
      return (
        <SecretPickStep
          step={s}
          snap={snap}
          onChange={(n) => {
            now = n as SecretPick;
            set(now);
          }}
          inner={() => null}
          after={() => null}
        />
      );
    }
    render(<Harness />);
    await user.click(screen.getByRole("button", { name: "Add option" }));
    expect(now.pick.kind === "option" && now.pick.options.length).toBe(3);
    await user.selectOptions(screen.getByLabelText("What they pick"), "number");
    expect(now.pick).toEqual({ kind: "number", min: 0, max: 5 });
    await user.selectOptions(screen.getByLabelText("Who wins"), "lowest");
    expect(now.pick).toEqual({ kind: "number", min: 0, max: 5, lowest: true });
    await user.selectOptions(screen.getByLabelText("What they pick"), "card");
    await user.click(screen.getByLabelText("They may pick no card"));
    expect(now.pick).toEqual({ kind: "card", optional: true });
    expect(screen.queryByLabelText("Whose")).toBeNull();
    await user.selectOptions(screen.getByLabelText("Who picks"), "opponent");
    expect(now.who).toBe("opponent");
  });
});

describe("the secret phase", () => {
  it("is set on a turn phase and leaves nothing behind when turned off", async () => {
    const user = userEvent.setup();
    const phase: Phase = { id: "clash", name: "Clash", description: "" };
    let now = phase;
    function Harness() {
      const [p, set] = useState(phase);
      return (
        <SecretPhaseFields
          phase={p}
          snap={snap}
          onChange={(n) => {
            now = n;
            set(n);
          }}
        />
      );
    }
    render(<Harness />);
    const on = screen.getByLabelText("Clash: everyone places cards in secret");
    await user.click(on);
    expect(now.secret).toEqual({ cards: 1 });
    await user.selectOptions(screen.getByLabelText("Clash: cards placed"), "0");
    await user.selectOptions(screen.getByLabelText("Clash: order"), "attack");
    await user.selectOptions(screen.getByLabelText("Clash: goes first"), "lowest");
    expect(now.secret).toEqual({ cards: 0, order: "attack", lowest: true });
    await user.selectOptions(screen.getByLabelText("Clash: order"), "");
    expect(now.secret).toEqual({ cards: 0 });
    await user.click(on);
    expect(now).toEqual(phase);
  });

  it("shows your placed cards, how many the others have, and says when you are ready", async () => {
    const user = userEvent.setup();
    const act = vi.fn();
    const view = {
      status: { type: "playing" },
      choice: null,
      priority: null,
      players: [{ index: 0 }, { index: 1 }],
      zones: [{ zoneId: "hand", owner: 0, cards: [{ instance: 4, name: "Ember Fox" }, { instance: 5, name: "Flood" }] }],
      secret: { picking: [0, 1], placed: [1, 2], cards: [4], most: 2, shown: false },
    } as unknown as MatchView;
    const names = (p: number) => ["Ann", "Bo"][p];
    const { rerender } = render(<SecretPanel view={view} seat={0} act={act} nameOf={names} />);
    expect(screen.getByText(/Bo: 2 cards face down, still picking/)).toBeInTheDocument();
    expect(screen.queryByText("Flood")).toBeNull();
    await user.click(screen.getByRole("button", { name: "Take back Ember Fox" }));
    expect(act).toHaveBeenLastCalledWith({ type: "takeBack", instance: 4 }, 0);
    await user.click(screen.getByRole("button", { name: "I'm ready" }));
    expect(act).toHaveBeenLastCalledWith({ type: "pass" }, 0);
    rerender(<SecretPanel view={{ ...view, secret: { ...view.secret!, picking: [1] } }} seat={0} act={act} nameOf={names} />);
    expect(screen.getByText("Ann is ready")).toBeInTheDocument();
    expect(screen.queryByRole("button")).toBeNull();
  });
});
