// Homebrew's terms of use: asked for once before anything else, and readable
// again under Settings, About.
import { useEffect, useState, type ReactNode } from "react";
import { api, errorMessage } from "../api/client";
import type { TermsView } from "../api/types";
import { useApp } from "../state/AppContext";
import { Consent, TermsWindow } from "./Consent";

/** Shows the app only once the terms in force were agreed to. */
export function TermsGate({ children }: { children: ReactNode }) {
  const { info } = useApp();
  return info && !info.termsAccepted ? <AskForTerms /> : <>{children}</>;
}

function useTerms() {
  const [terms, setTerms] = useState<TermsView | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    api.termsOfUse().then(setTerms, (e) => setError(errorMessage(e)));
  }, []);
  return { terms, error, setError };
}

function AskForTerms() {
  const { refresh } = useApp();
  const { terms, error, setError } = useTerms();
  return (
    <Consent
      heading="Before you start"
      view={terms}
      error={error}
      onAgree={async (text) => {
        await api.agreeToTerms(text);
        await refresh();
      }}
      declineLabel="Quit"
      onDecline={() => void api.quitApp().catch((e) => setError(errorMessage(e)))}
    >
      Please read the terms of use. In short: your games are yours, you are responsible for them, and if you share or sell a game you need terms of your own for its players.
    </Consent>
  );
}

export function TermsDialog({ onClose }: { onClose: () => void }) {
  const { terms, error } = useTerms();
  return <TermsWindow title="Terms of use" view={terms ?? undefined} error={error} onClose={onClose} />;
}
