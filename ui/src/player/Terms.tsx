// Terms in Homebrew Player: ours before anything else, and those of a game's
// creator before the game opens. The Player's commands refuse without them.
import { useEffect, useState, type ReactNode } from "react";
import { errorMessage } from "../api/client";
import type { TermsView } from "../api/types";
import { Consent, TermsWindow } from "../terms/Consent";
import { playerApi, type InstalledGame } from "./api";

/** Shows the Player only once its terms were agreed to. Trying a game out from Homebrew asks for nothing. */
export function PlayerTermsGate({ children }: { children: ReactNode }) {
  const [state, setState] = useState<"loading" | "ask" | "done">("loading");
  const [view, setView] = useState<TermsView | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    void (async () => {
      try {
        const v = (await playerApi.info())?.preview ? null : await playerApi.terms();
        setView(v ?? null);
        setState(v && !v.agreement ? "ask" : "done");
      } catch (e) {
        setError(errorMessage(e));
        setState("ask");
      }
    })();
  }, []);
  if (state === "loading") return null;
  if (state === "done") return <>{children}</>;
  return (
    <Consent
      heading="Before you play"
      view={view}
      error={error}
      onAgree={async (text) => {
        await playerApi.agreeToTerms(text);
        setState("done");
      }}
      declineLabel="Quit"
      onDecline={() => void playerApi.quit()}
    >
      Homebrew Player opens games made by independent creators. Please read its terms of use. A game can have terms of its own, which you see before you play it.
    </Consent>
  );
}

export type GameToAgree = Pick<InstalledGame, "id" | "name" | "publisher">;

/** The game's terms when the player still has to agree to them. */
export async function termsToAsk(id: string): Promise<TermsView | null> {
  const v = await playerApi.terms(id);
  return v && !v.agreement ? v : null;
}

export function GameTerms({ game, view, onDone, onDecline, standalone }: { game: GameToAgree; view: TermsView; onDone: () => Promise<void>; onDecline: () => void; standalone: boolean }) {
  const [cover, setCover] = useState<string | null>(null);
  useEffect(() => {
    void playerApi.cover(game.id).then(setCover, () => undefined);
  }, [game.id]);
  return (
    <Consent
      heading={game.name}
      picture={cover}
      view={view}
      onAgree={async (text) => {
        await playerApi.agreeToTerms(text, game.id);
        await onDone();
      }}
      declineLabel={standalone ? "Quit" : "Back to the library"}
      onDecline={onDecline}
    >
      These are the terms of <strong>{game.publisher}</strong>, who made this game. This agreement is between you and them. LUXA Studios, the maker of Homebrew Player, is not part of it.
    </Consent>
  );
}

/** Buttons to read the terms again: the game's, and Homebrew Player's. */
export function TermsButtons({ game }: { game?: Pick<InstalledGame, "id" | "name"> }) {
  const [open, setOpen] = useState<"game" | "player" | null>(null);
  const [view, setView] = useState<TermsView | null | undefined>(undefined);
  const [error, setError] = useState<string | null>(null);
  const show = (which: "game" | "player") => {
    setView(undefined);
    setError(null);
    setOpen(which);
    playerApi.terms(which === "game" ? game?.id : undefined).then(setView, (e) => setError(errorMessage(e)));
  };
  return (
    <div className="row wrap">
      {game && (
        <button type="button" className="small" onClick={() => show("game")}>
          Terms of this game
        </button>
      )}
      <button type="button" className="small" onClick={() => show("player")}>
        Homebrew Player terms
      </button>
      {open && <TermsWindow title={open === "game" ? `Terms of ${game?.name}` : "Homebrew Player terms"} view={view} error={error} onClose={() => setOpen(null)} />}
    </div>
  );
}
