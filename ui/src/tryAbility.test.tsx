// "Try it here": an ability run on a pretend board from the card editor.
import { render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { beforeEach, expect, it, vi } from "vitest";
import type { MatchView } from "./api/types";
import { demoSnapshot } from "./test/demoSnapshot";
import type { AbilityTrial } from "./effects/rulesApi";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", async (orig) => ({ ...(await orig<object>()), invoke }));

import { FindingsOf, useCardFindings } from "./effects/checker";
import { TryAbility } from "./effects/TryAbility";

const snap = demoSnapshot();
const card = (health: number) => ({ instance: 7, name: "Bear", values: { health }, counters: {}, keywords: [], place: null, tapped: false, faceDown: false, controller: 1, owner: 1, attachedTo: null });
const board = (health: number, choice: unknown = null) =>
  ({
    players: [0, 1].map((index) => ({ index, name: "", resources: [], pools: [] })),
    zones: [{ zone: "field", name: "Field", owner: 1, role: "play", count: 1, cards: [card(health)] }],
    log: [],
    choice,
  }) as unknown as MatchView;
const target = { player: 0, prompt: "Choose a card", min: 1, max: 1, options: [{ type: "card", instance: 7, name: "Bear" }] };

let answer: (ask: { answers: number[][]; anyway: boolean }) => AbilityTrial;
const asks = () => invoke.mock.calls.filter((c) => c[0] === "try_ability").map((c) => c[1].ask);

beforeEach(() => {
  invoke.mockReset();
  invoke.mockImplementation(async (cmd: string, args: { ask: never }) => (cmd === "try_ability" ? answer(args.ask) : []));
});

const values = { health: 4 };
function Editor({ name }: { name: string }) {
  const list = useCardFindings("p", true, { id: "c", cardTypeId: "t", name, values });
  return (
    <FindingsOf list={list} back>
      <TryAbility id="a" snap={snap} />
    </FindingsOf>
  );
}

it("asks for the targets, then shows what changed", async () => {
  const user = userEvent.setup();
  answer = (ask) => (ask.answers.length ? { before: board(3), after: board(1), happened: ["Bear took 2 damage"] } : { before: board(3), after: board(3, target), happened: [] });
  const { rerender } = render(<Editor name="Imp" />);
  await user.click(screen.getByRole("button", { name: "Try it here" }));
  const choice = await screen.findByRole("region", { name: "Choice" });
  expect(choice).not.toHaveTextContent("on the table");
  await user.click(within(choice).getByRole("radio"));
  await user.click(within(choice).getByRole("button", { name: "Confirm" }));
  expect(await screen.findByText("Bear took 2 damage")).toBeInTheDocument();
  expect(screen.queryByRole("region", { name: "Choice" })).toBeNull();
  expect(screen.getByRole("region", { name: "After" })).toHaveTextContent("3 → 1");
  const [first, second] = asks();
  expect(first).toMatchObject({ card: { id: "c", name: "Imp", values }, ability: "a", back: true, answers: [], anyway: false });
  expect(second).toEqual({ ...first, answers: [[0]] });

  // The card changed: the result says it is old. Choosing again keeps the board.
  rerender(<Editor name="Imp 2" />);
  expect(screen.getByText(/has changed since/)).toBeInTheDocument();
  await user.click(screen.getByRole("button", { name: "Choose again" }));
  await screen.findByRole("region", { name: "Choice" });
  expect(asks().at(-1)).toEqual(first);
  await user.click(screen.getByRole("button", { name: "Try it again" }));
  expect(asks().at(-1).card.name).toBe("Imp 2");
});

it("says why nothing would happen, and runs it anyway", async () => {
  const user = userEvent.setup();
  answer = (ask) => ({ before: board(3), after: board(ask.anyway ? 2 : 3), happened: [], blocked: ask.anyway ? undefined : "it isn't the end phase" });
  render(<Editor name="Imp" />);
  await user.click(screen.getByRole("button", { name: "Try it here" }));
  expect(await screen.findByText(/it isn't the end phase/)).toBeInTheDocument();
  expect(screen.queryByRole("region", { name: "After" })).toBeNull();
  await user.click(screen.getByRole("button", { name: "Run it anyway" }));
  expect(await screen.findByRole("region", { name: "After" })).toHaveTextContent("3 → 2");
  expect(asks()[1].seed).toBe(asks()[0].seed);
});

it("shows a problem, and is not there outside the card editor", async () => {
  const user = userEvent.setup();
  answer = () => {
    throw new Error("finish the ability first");
  };
  const { unmount } = render(<Editor name="Imp" />);
  await user.click(screen.getByRole("button", { name: "Try it here" }));
  expect(await screen.findByText(/finish the ability first/)).toBeInTheDocument();
  unmount();
  render(<TryAbility id="a" snap={snap} />);
  expect(screen.queryByRole("button")).toBeNull();
});
