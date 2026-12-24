import { useEffect, useRef, useState } from "react";
import { useApp } from "../state/AppContext";
import { readyApi } from "./api";

/** The very first launch: a demo game is made and appears under Recent
 *  projects. Says so while it is being made; afterwards the list shows it. */
export function FirstGame() {
  const { info, config, refresh } = useApp();
  const [making, setMaking] = useState(false);
  const asked = useRef(false);
  const fresh = !!info?.startupNotices.some((n) => n.kind === "created_defaults") && config?.recentProjects.length === 0;

  useEffect(() => {
    if (!fresh || asked.current) return;
    asked.current = true;
    setMaking(true);
    readyApi
      .firstGame()
      .then((made) => (made ? refresh() : undefined))
      // Without it, a demo game can still be made from New project.
      .catch(() => {})
      .finally(() => setMaking(false));
  }, [fresh, refresh]);

  return making ? (
    <p className="muted" role="status">
      Setting up a demo game for you to try and take apart…
    </p>
  ) : null;
}
