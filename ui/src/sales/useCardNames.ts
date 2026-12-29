import { useEffect, useMemo, useState } from "react";
import { api } from "../api/client";
import type { Card, GameRules } from "../api/types";

/** The open project's rules and its cards' names, to say what is sold. */
export function useCardNames(project: string | undefined) {
  const [data, setData] = useState<{ rules: GameRules; cards: Card[] } | null>(null);
  useEffect(() => {
    setData(null);
    if (project) void Promise.all([api.getSetup(), api.listCards({})]).then(([s, cards]) => setData({ rules: s.rules, cards }), () => undefined);
  }, [project]);
  const names = useMemo(() => new Map(data?.cards.map((c) => [c.id, c.name])), [data]);
  return { rules: data?.rules, cardName: (id: string) => names.get(id) };
}
